const spanish = navigator.language.startsWith("es");
const message = document.getElementById("status");
const password = document.getElementById("password");
const panel = `https://${location.hostname.slice("jellyfin.".length)}`;
const quick = document.getElementById("quick-connect");
const number = document.createElement("a");
number.href = `${panel}/#services/tele`;
number.textContent = spanish ? "Escribe el número en el panel" : "Enter the number in the panel";
quick.replaceChildren(spanish ? "Elige «Conexión rápida» en la pantalla de inicio de sesión. " : "Choose Quick Connect on the login screen. ", number, ".");
const sheet = document.createElement("a");
sheet.href = `${panel}/#services/enter-jellyfin`;
sheet.textContent = spanish ? "Usar la hoja de contraseña del panel" : "Use the password sheet in the panel";
password.replaceChildren(sheet);
if (spanish) {
  document.documentElement.lang = "es";
  document.title = document.getElementById("title").textContent = "Películas y series";
  document.getElementById("login").textContent = "Abrir la pantalla de inicio de sesión de Jellyfin";
}

async function enter() {
  const ticket = location.hash.slice(1);
  history.replaceState(null, "", location.pathname);
  if (!ticket) throw new Error();
  message.textContent = spanish ? "Abriendo el reproductor…" : "Opening the player…";
  // Send the origin for the POST check. The ticket stays in the body.
  const answer = await fetch(location.pathname, {
    method: "POST", body: ticket, credentials: "omit", cache: "no-store", redirect: "error", referrerPolicy: "origin",
  });
  if (!answer.ok) throw new Error();
  const { Id, UserId, AccessToken } = await answer.json();
  if (!Id || !UserId || !AccessToken) throw new Error();

  // Jellyfin Web 12.2 reads this server list on startup.
  const key = "jellyfin_credentials";
  const saved = JSON.parse(localStorage.getItem(key)) ?? { Servers: [] };
  if (!Array.isArray(saved.Servers)) throw new Error();
  const others = saved.Servers.filter((s) => s && s.Id !== Id && s.ManualAddress !== location.origin);
  const server = {
    Id, UserId, AccessToken, Name: location.hostname, ManualAddress: location.origin,
    manualAddressOnly: true, LastConnectionMode: 2, DateLastAccessed: Date.now(),
  };
  localStorage.setItem(key, JSON.stringify({ ...saved, Servers: [server, ...others] }));
  location.replace("/web/");
}

enter().catch(() => {
  message.textContent = spanish ? "No se pudo entrar sin contraseña." : "Could not enter without a password.";
});
