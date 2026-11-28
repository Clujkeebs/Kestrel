package sh.kestrel.android.metal

import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL

/**
 * Talks to your own kestrel-runner's phone bridge (`kestrel-runner --serve`).
 * No third-party code: HttpURLConnection + a tiny JSON codec, so the whole
 * network surface fits on one screen.
 */
object MetalClient {
    data class Reply(val text: String, val status: String, val realm: String, val error: String?)

    /** null = OK to call; otherwise why not. Plain http is only allowed to your own network. */
    fun urlProblem(raw: String): String? {
        val u = raw.trim().trimEnd('/')
        if (u.isEmpty()) return "Add your runner's address."
        if (u.any { it.isWhitespace() }) return "No spaces allowed."
        val scheme = u.substringBefore("://", missingDelimiterValue = "")
        val host = u.substringAfter("://").substringBefore('/').substringBefore('?').substringBeforeLast(':').trim('[', ']')
        if (host.isEmpty()) return "Missing host name."
        return when (scheme) {
            "https" -> null
            "http" -> if (isPrivateHost(host)) null else "Use https:// — plain http is only allowed on your LAN or tailnet."
            else -> "Start with https://"
        }
    }

    /** Loopback, RFC 1918, Tailscale (100.64/10, *.ts.net) and .local hosts. */
    fun isPrivateHost(host: String): Boolean {
        val h = host.lowercase()
        if (h == "localhost" || h.endsWith(".local") || h.endsWith(".ts.net") || h == "::1") return true
        val o = h.split('.').mapNotNull { it.toIntOrNull() }
        if (o.size != 4 || o.any { it !in 0..255 }) return false
        return o[0] == 127 || o[0] == 10 || (o[0] == 192 && o[1] == 168) || (o[0] == 172 && o[1] in 16..31) || (o[0] == 100 && o[1] in 64..127)
    }

    fun credentialsProblem(username: String, password: String): String? = when {
        username.trim().length < 2 -> "Enter your email or Kestrel username."
        password.length < 8 -> "Passwords are at least 8 characters."
        else -> null
    }

    fun loginBody(username: String, password: String): String =
        "{\"username\":${Json.quote(username.trim())},\"password\":${Json.quote(password)}}"

    /** Sign in (or create the account): returns the session id, or an error message. */
    fun login(baseUrl: String, username: String, password: String, create: Boolean = false): Pair<String?, String?> {
        urlProblem(baseUrl)?.let { return null to it }
        credentialsProblem(username, password)?.let { return null to it }
        val conn = URL(baseUrl.trim().trimEnd('/') + if (create) "/v1/signup" else "/v1/login").openConnection() as HttpURLConnection
        return try {
            conn.requestMethod = "POST"
            conn.connectTimeout = 10_000
            conn.readTimeout = 30_000
            conn.instanceFollowRedirects = false
            conn.doOutput = true
            conn.setRequestProperty("X-Kestrel", "1")
            conn.setRequestProperty("Content-Type", "application/json")
            conn.outputStream.use { it.write(loginBody(username, password).toByteArray(Charsets.UTF_8)) }
            val code = conn.responseCode
            val body = (if (code in 200..299) conn.inputStream else conn.errorStream)?.use { it.readBytes().toString(Charsets.UTF_8) }.orEmpty()
            val obj = Json.parseObject(body)
            if (code in 200..299 && !obj["session"].isNullOrBlank()) obj["session"] to null else null to (obj["error"] ?: "Sign-in failed ($code).")
        } catch (e: IOException) {
            null to "Couldn't reach your Kestrel: ${e.message ?: e.javaClass.simpleName}"
        } finally {
            conn.disconnect()
        }
    }

    fun askBody(text: String, realmId: String?): String =
        buildString {
            append("{\"text\":").append(Json.quote(text))
            if (!realmId.isNullOrBlank()) append(",\"realmId\":").append(Json.quote(realmId))
            append('}')
        }

    fun parseReply(code: Int, body: String): Reply {
        val obj = Json.parseObject(body)
        val err = obj["error"]
        return when {
            code == 401 -> Reply("", "error", "", "You've been signed out of your Kestrel — sign in again in Settings.")
            code == 429 -> Reply("", "error", "", err ?: "Your runner is busy — try again in a moment.")
            code !in 200..299 -> Reply("", "error", "", err ?: "Your runner answered $code.")
            obj["needsSetup"] == "true" -> Reply("", "error", "", err ?: "Add your model key on your Kestrel first.")
            else -> Reply(obj["reply"].orEmpty(), obj["status"] ?: "ok", obj["realm"].orEmpty(), err)
        }
    }

    /** Blocking: call from Dispatchers.IO. */
    fun ask(baseUrl: String, token: String, text: String, realmId: String? = null): Reply {
        urlProblem(baseUrl)?.let { return Reply("", "error", "", it) }
        val conn = URL(baseUrl.trim().trimEnd('/') + "/v1/ask").openConnection() as HttpURLConnection
        return try {
            conn.requestMethod = "POST"
            conn.connectTimeout = 10_000
            conn.readTimeout = 15 * 60_000 // an agent turn can take a while
            conn.instanceFollowRedirects = false
            conn.doOutput = true
            conn.setRequestProperty("Authorization", "Bearer ${token.trim()}")
            conn.setRequestProperty("X-Kestrel", "1")
            conn.setRequestProperty("Content-Type", "application/json")
            conn.outputStream.use { it.write(askBody(text, realmId).toByteArray(Charsets.UTF_8)) }
            val code = conn.responseCode
            val stream = if (code in 200..299) conn.inputStream else conn.errorStream
            val body = stream?.use { s -> s.readBytes().take(256 * 1024).toByteArray().toString(Charsets.UTF_8) }.orEmpty()
            parseReply(code, body)
        } catch (e: IOException) {
            Reply("", "error", "", "Couldn't reach your runner: ${e.message ?: e.javaClass.simpleName}")
        } finally {
            conn.disconnect()
        }
    }
}

/** Just enough JSON for the bridge: quote strings, read top-level string fields. */
object Json {
    fun quote(s: String): String =
        buildString {
            append('"')
            for (c in s) {
                when (c) {
                    '"' -> append("\\\"")
                    '\\' -> append("\\\\")
                    '\n' -> append("\\n")
                    '\r' -> append("\\r")
                    '\t' -> append("\\t")
                    else -> if (c < ' ') append("\\u%04x".format(c.code)) else append(c)
                }
            }
            append('"')
        }

    /** Top-level string (and stringified scalar) fields of an object. Nested values are skipped. */
    fun parseObject(src: String): Map<String, String> {
        val out = HashMap<String, String>()
        var i = src.indexOf('{').takeIf { it >= 0 } ?: return out
        i++
        fun ws() { while (i < src.length && src[i].isWhitespace()) i++ }
        fun str(): String {
            val sb = StringBuilder()
            i++ // opening quote
            while (i < src.length && src[i] != '"') {
                if (src[i] == '\\' && i + 1 < src.length) {
                    i++
                    when (val e = src[i]) {
                        'n' -> sb.append('\n'); 't' -> sb.append('\t'); 'r' -> sb.append('\r'); 'b' -> sb.append('\b'); 'f' -> sb.append('\u000C')
                        'u' -> { if (i + 4 < src.length) { sb.append(src.substring(i + 1, i + 5).toInt(16).toChar()); i += 4 } }
                        else -> sb.append(e)
                    }
                } else sb.append(src[i])
                i++
            }
            i++ // closing quote
            return sb.toString()
        }
        fun skip() {
            ws()
            when (src.getOrNull(i)) {
                '"' -> str()
                '{', '[' -> {
                    var depth = 0
                    while (i < src.length) {
                        when (src[i]) {
                            '"' -> { str(); continue }
                            '{', '[' -> depth++
                            '}', ']' -> { depth--; if (depth == 0) { i++; return } }
                        }
                        i++
                    }
                }
                else -> while (i < src.length && src[i] != ',' && src[i] != '}') i++
            }
        }
        while (i < src.length) {
            ws()
            if (src.getOrNull(i) != '"') break
            val key = str()
            ws(); if (src.getOrNull(i) == ':') i++; ws()
            when (src.getOrNull(i)) {
                '"' -> out[key] = str()
                '{', '[' -> skip()
                else -> {
                    val start = i
                    while (i < src.length && src[i] != ',' && src[i] != '}') i++
                    val raw = src.substring(start, i).trim()
                    if (raw != "null") out[key] = raw
                }
            }
            ws(); if (src.getOrNull(i) == ',') i++ else break
        }
        return out
    }
}
