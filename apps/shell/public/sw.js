/* Kestrel service worker: shows push notifications from your Kestrel server.
 * It caches nothing (no stale or signed-out pages), it only receives pushes. */
self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (e) => e.waitUntil(self.clients.claim()));

self.addEventListener("push", (event) => {
  let d = {};
  try {
    d = event.data ? event.data.json() : {};
  } catch {
    d = { title: "Kestrel", body: event.data ? event.data.text() : "" };
  }
  event.waitUntil(
    self.registration.showNotification(String(d.title || "Kestrel"), {
      body: String(d.body || ""),
      tag: String(d.tag || "kestrel"),
      icon: "/icon-192.png",
      badge: "/icon-192.png",
    }),
  );
});

self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  event.waitUntil(
    self.clients.matchAll({ type: "window", includeUncontrolled: true }).then((list) => {
      for (const c of list) if ("focus" in c) return c.focus();
      return self.clients.openWindow("/");
    }),
  );
});
