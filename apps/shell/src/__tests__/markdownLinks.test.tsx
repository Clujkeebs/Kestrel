import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { Markdown, plainKeys, shortUrl } from "../lib/markdown";

// A real-shaped OAuth sign-in link: underscores in its keys, an encoded redirect (%2F), a state.
const OAUTH =
  "https://mcp.zapier.com/authorize?response_type=code&client_id=kestrel_os_9f2&redirect_uri=https%3A%2F%2Fkestrel.sh%2Foauth%2Fcallback&code_challenge=Ab_cD-ef_12&state=s_8f_2c_a1";

/** What the chat renders: the same path AssistantBubble takes. */
const chat = (text: string) => renderToStaticMarkup(<Markdown source={plainKeys(text)} />);
const visible = (html: string) => html.replace(/<[^>]+>/g, "");

describe("links in chat replies (setup chat leaked a Zapier sign-in URL as text)", () => {
  it("leaves addresses untouched by the field-key cleanup", () => {
    expect(plainKeys(`Sign in here: ${OAUTH}`)).toBe(`Sign in here: ${OAUTH}`);
    expect(plainKeys(`[Connect Zapier](${OAUTH}) then list_price stays`)).toBe(`[Connect Zapier](${OAUTH}) then list price stays`);
  });

  it("renders a markdown sign-in link as one button with the whole address behind it", () => {
    const html = chat(`Zapier needs you to sign in: [Connect Zapier](${OAUTH})`);
    expect(html).toContain(`href="${OAUTH.replace(/&/g, "&amp;")}"`);
    expect(html.match(/<a /g)).toHaveLength(1);
    expect(visible(html)).toContain("Sign in at mcp.zapier.com");
    // None of the query string shows as text, and no underscore became italics.
    expect(visible(html)).not.toMatch(/client_id|redirect_uri|%2F|code_challenge/);
    expect(html).not.toContain("<em>");
  });

  it("renders a bare sign-in address the same way", () => {
    const html = chat(`Open ${OAUTH} to finish.`);
    expect(html.match(/<a /g)).toHaveLength(1);
    expect(visible(html)).toBe("Open Sign in at mcp.zapier.com to finish.");
  });

  it("shows an ordinary long address as its site and path, never the query", () => {
    const url = "https://docs.example.com/guides/connect_apps?ref=setup_chat&utm_source=a%2Fb";
    const html = chat(`See ${url}`);
    expect(html).toContain(`href="${url.replace(/&/g, "&amp;")}"`);
    expect(visible(html)).toBe("See docs.example.com/guides/connect_apps");
    // A link whose text is the address itself reads short too.
    expect(visible(chat(`[${url}](${url})`))).toBe("docs.example.com/guides/connect_apps");
    expect(shortUrl("not a url")).toBe("not a url");
  });
});
