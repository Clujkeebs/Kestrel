import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { launch, openPage, startServer } from "./harness.mjs";

let server;
let browser;
before(async () => {
  server = await startServer();
  browser = await launch();
});
after(async () => {
  await browser?.close();
  server?.kill();
});

test("Meetings: a live transcript survives the mic restarting, is saved, and becomes notes and tasks", async () => {
  const { page, context, errors } = await openPage(browser, { fakeTauri: true });
  await page.evaluate(() => {
    // A fake microphone like Safari's: hears a phrase per session, then ends on its own after a pause.
    const said = [["Okay, let's start with the Halflight hoodie."], ["Sam will order samples by Friday."]];
    let session = 0;
    window.SpeechRecognition = window.webkitSpeechRecognition = class {
      start() {
        const phrases = said[session++] ?? [];
        this.t = setTimeout(() => {
          const live = [{ transcript: "Sam will" }];
          live.isFinal = false;
          if (phrases.length && session === 2) this.onresult?.({ resultIndex: 0, results: [live] });
          phrases.forEach((p) => {
            const res = [{ transcript: p }];
            res.isFinal = true;
            this.onresult?.({ resultIndex: 0, results: [res] });
          });
          if (session < 3) this.onend?.(); // ends by itself; the recorder starts it again
        }, 1200);
      }
      stop() {
        clearTimeout(this.t);
        setTimeout(() => this.onend?.(), 10);
      }
    };
  });
  await page.keyboard.press("Control+k");
  await page.keyboard.type("meetings");
  await page.keyboard.press("Enter");
  const win = page.getByTestId("meetings");
  await win.waitFor();
  await win.getByLabel("Meeting name").fill("Halflight sync");
  await win.getByRole("button", { name: "Record" }).click();
  await win.getByText("Listening…").waitFor();
  await win.getByText("Okay, let's start with the Halflight hoodie.").waitFor({ timeout: 5000 });
  await win.getByText("Sam will order samples by Friday.").waitFor({ timeout: 5000 });
  await win.getByRole("button", { name: "Stop recording" }).click();

  await win.getByText(/Saved to Meetings\/.* Halflight sync\.md/).waitFor({ timeout: 5000 });
  const saved = await page.evaluate(() => JSON.parse(sessionStorage.getItem("__fakeRealmDb") ?? "{}").uploads ?? []);
  assert.equal(saved.at(-1)?.folder, "Meetings");

  // The saved meeting shows in the list and opens with its transcript.
  await win.getByRole("button", { name: /Halflight sync/ }).click();
  await win.getByText(/\[00:0\d\] Sam will order samples by Friday\./).waitFor();

  // One tap hands it to the agent with instructions to summarise and not send anything.
  await win.getByRole("button", { name: "Make notes and tasks" }).click();
  await page.getByText(/I just recorded a meeting\. Read the transcript at \/home\/op\/Meetings\//).first().waitFor({ timeout: 5000 });
  assert.deepEqual(errors, []);
  await context.close();
});
