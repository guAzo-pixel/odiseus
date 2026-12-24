// Shows the notices of the server, also with the page closed (docs/specs/notices.md).
addEventListener("push", (e) => {
  const { title, body, tag } = e.data?.json() ?? { title: "Odiseus" };
  e.waitUntil(registration.showNotification(title, { body, tag, icon: "/icon-512.png" }));
});
addEventListener("notificationclick", (e) => {
  e.notification.close();
  e.waitUntil(clients.matchAll({ type: "window" }).then((all) => (all[0] ? all[0].focus() : clients.openWindow("/"))));
});
