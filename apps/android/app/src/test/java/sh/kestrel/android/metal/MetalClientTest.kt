package sh.kestrel.android.metal

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class MetalClientTest {
    @Test
    fun plainHttpOnlyToYourOwnNetwork() {
        assertNull(MetalClient.urlProblem("https://metal.example.com"))
        assertNull(MetalClient.urlProblem("http://192.168.1.20:7171"))
        assertNull(MetalClient.urlProblem("http://100.101.7.3:7171/"))
        assertNull(MetalClient.urlProblem("http://homeserver.tail1234.ts.net:7171"))
        assertNull(MetalClient.urlProblem("http://localhost:7171"))
        assertNotNull(MetalClient.urlProblem("http://metal.example.com"))
        assertNotNull(MetalClient.urlProblem("http://8.8.8.8:7171"))
        assertNotNull(MetalClient.urlProblem("ftp://x"))
        assertNotNull(MetalClient.urlProblem(""))
        assertFalse(MetalClient.isPrivateHost("172.32.0.1"))
        assertTrue(MetalClient.isPrivateHost("172.20.0.1"))
    }

    @Test
    fun signInIsAUsernameAndPassword() {
        assertNull(MetalClient.credentialsProblem("sam", "correct horse"))
        assertNotNull(MetalClient.credentialsProblem("", "correct horse"))
        assertNotNull(MetalClient.credentialsProblem("sam", "short"))
        assertEquals("{\"username\":\"sam\",\"password\":\"p\\\"w d\"}", MetalClient.loginBody(" sam ", "p\"w d"))
    }

    @Test
    fun requestBodiesAreEscaped() {
        val b = MetalClient.askBody("say \"hi\"\nnow \\ ok", "realm_ebay")
        assertEquals("{\"text\":\"say \\\"hi\\\"\\nnow \\\\ ok\",\"realmId\":\"realm_ebay\"}", b)
        assertEquals("{\"text\":\"x\"}", MetalClient.askBody("x", null))
    }

    @Test
    fun repliesParseAndErrorsExplainThemselves() {
        val ok = MetalClient.parseReply(200, """{"reply":"All quiet: 0 new orders.\n","status":"needs_you","realm":"eBay Resell","extra":{"a":[1,2,"]}"]}}""")
        assertEquals("All quiet: 0 new orders.\n", ok.text)
        assertEquals("needs_you", ok.status)
        assertEquals("eBay Resell", ok.realm)
        assertNull(ok.error)
        assertTrue(MetalClient.parseReply(401, "{}").error!!.contains("sign in again"))
        assertTrue(MetalClient.parseReply(400, """{"error":"Add your Kilo Gateway key in Settings first.","needsSetup":true}""").error!!.contains("Kilo"))
        assertEquals("busy", MetalClient.parseReply(429, """{"error":"busy"}""").error)
        assertEquals("é", Json.parseObject("""{"k":"é"}""")["k"])
    }
}
