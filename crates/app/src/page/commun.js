"use strict";
// Outils communs aux fenêtres Mails et Drive. Tout texte venu de Google passe par `textContent` :
// jamais par du HTML, sauf le corps d'un mail, nettoyé puis enfermé dans un cadre sans script.

const $ = (s) => document.querySelector(s);

const ICONS = {
  mail: "M2.5 4.5h13v9.5h-13zM2.5 5l6.500 5l6.500-5",
  write: "M11.500 3l3.500 3.500L6.500 15H3v-3.500zM10 4.500L13.500 8",
  inbox: "M2.500 10l2-6.500h9l2 6.500v4.500h-13zM2.500 10h3.500l1 2h4l1-2h3.500",
  star: "M9 2.300l2.100 4.300l4.700.700l-3.400 3.300l.800 4.700L9 13.100l-4.200 2.200l.800-4.700L2.200 7.300l4.700-.700z",
  send: "M2.500 9L15.500 3L11 15.500L8.500 10zM8.500 10L15.500 3",
  draft: "M4 2.500h7l3 3v10H4zM6.500 8.500h5M6.500 11.500h5",
  all: "M3 6h12M3 9h12M3 12h12",
  spam: "M9 2.500l6.500 11.500h-13zM9 7v3.500M9 12.300v.100",
  trash: "M3.500 5h11M7 5V3h4v2M5 5l.700 10h6.600L13 5M7.700 7.500v5M10.300 7.500v5",
  archive: "M2.500 3.500h13v3h-13zM3.500 6.500v8h11v-8M7 9.500h4",
  unread: "M2.500 5.500h9M2.500 5.500v9h13V9M2.500 6l6.500 5l3.500-2.700M14.500 5.500m-1.800 0a1.800 1.800 0 1 0 3.600 0a1.800 1.800 0 1 0-3.600 0",
  tag: "M2.500 3h6l7 7l-5.500 5.500l-7.500-7.500zM5.800 6.200v.100",
  find: "M8 8m-5 0a5 5 0 1 0 10 0a5 5 0 1 0-10 0M11.700 11.700L15.500 15.500",
  close: "M4.500 4.500l9 9M13.500 4.500l-9 9",
  down: "M9 3v8.500M5.500 8.500L9 12l3.500-3.500M3.500 15h11",
  up: "M9 12V3.500M5.500 6.500L9 3l3.500 3.500M3.500 15h11",
  reload: "M14.500 9a5.500 5.500 0 1 1-1.700-4M14.500 2.500V5.500h-3",
  reply: "M7 4L2.500 8L7 12M2.500 8H10a5 5 0 0 1 5 5v1.500",
  replyall: "M9 4L5 8l4 4M5.500 4l-4 4l4 4M5 8h6a4.500 4.500 0 0 1 4.500 4.500v2",
  forward: "M11 4l4.500 4L11 12M15.500 8H8a5 5 0 0 0-5 5v1.500",
  clip: "M14.500 8L9 13.700a3.200 3.200 0 0 1-4.600-4.500L10 3.500a2.200 2.200 0 0 1 3.100 3.100L7.600 12a1 1 0 0 1-1.500-1.500L11 5.700",
  folder: "M2.500 4.500h4.500l1.500 2h7v8h-13z",
  file: "M4.500 2.500h6l3.500 3.500v9.500h-9.500zM10.500 2.500V6H14",
  image: "M2.500 3.500h13v11h-13zM2.500 12l3.500-4l3 3.500l2-2l4.500 4M11.500 6.500v.100",
  sheet: "M3 3h12v12H3zM3 7h12M3 11h12M7.500 3v12",
  slide: "M2.500 4h13v9h-13zM9 13v2.500M6 15.500h6",
  film: "M2.500 4h13v10h-13zM7.500 7v4l3.500-2z",
  sound: "M6.500 13.500V4l7.500-1.500v9.500M6.500 13.500a2 2 0 1 1-4 0a2 2 0 1 1 4 0M14 12a2 2 0 1 1-4 0a2 2 0 1 1 4 0",
  people: "M6.500 8.500m-2.500-2.500a2.500 2.500 0 1 0 5 0a2.500 2.500 0 1 0-5 0M2 15c0-3 2-4.500 4.500-4.500S11 12 11 15M11.500 4a2.300 2.300 0 0 1 0 4.500M13 11c2 .500 3 2 3 4",
  clock: "M9 9m-6.500 0a6.500 6.500 0 1 0 13 0a6.500 6.500 0 1 0-13 0M9 5.500V9l2.500 1.500",
  home: "M7 3h4l5 8.500l-2 3.500H4l-2-3.500zM7 3l4.800 8.500H16M11.800 11.500H6.500L4 15",
  more: "M4.500 9h.100M9 9h.100M13.500 9h.100",
  grid: "M3 3h5v5H3zM10 3h5v5h-5zM3 10h5v5H3zM10 10h5v5h-5z",
  plus: "M9 3.500v11M3.500 9h11",
  open: "M10.500 3H15v4.500M15 3L8.500 9.500M12.500 10v5H3V5.500h5",
  link: "M7.500 10.500l3-3M8 5.500l1.700-1.700a3 3 0 0 1 4.300 4.300L12.500 10M10 12.500l-1.700 1.700A3 3 0 0 1 4 10L5.500 8",
  move: "M2.500 4.500h4.500l1.500 2h7v8h-13zM6.500 10.500h5M9.500 8.500l2 2l-2 2",
  back: "M10.500 4L5.500 9l5 5",
  check: "M4 9.500l3.500 3.500L14.500 5.500",
  min: "M4 12h10",
  bold: "M5.500 3.500h4a2.700 2.700 0 0 1 0 5.400h-4zM5.500 8.900h4.700a2.800 2.800 0 0 1 0 5.600H5.500z",
  italic: "M8 3.500h5M5 14.500h5M11 3.500l-4 11",
  bullets: "M7 5h8M7 9h8M7 13h8M3.500 5h.100M3.500 9h.100M3.500 13h.100",
};

function icon(name) {
  const s = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  s.setAttribute("viewBox", "0 0 18 18");
  s.setAttribute("aria-hidden", "true");
  const p = document.createElementNS("http://www.w3.org/2000/svg", "path");
  p.setAttribute("d", ICONS[name] || ICONS.file);
  s.append(p);
  return s;
}

/// Fabrique un élément. `props` : attributs, `on…` pour les événements, `class`, `style`.
function h(tag, props, ...children) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props || {})) {
    if (v === undefined || v === null || v === false) continue;
    if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
    else if (k === "style") e.style.cssText = v;
    else if (k in e && k !== "list" && typeof v !== "string") e[k] = v;
    else e.setAttribute(k, v === true ? "" : v);
  }
  e.append(...children.flat(9).filter((c) => c !== undefined && c !== null && c !== false));
  return e;
}

const tool = (name, label, onclick, cls = "") =>
  h("button", { class: `icon ${cls}`, title: label, "aria-label": label, onclick }, icon(name));

const stop = (f) => (e) => {
  e.stopPropagation();
  f(e);
};

// ---- programme -------------------------------------------------------------------------------

const native = window.lucarneEssai || window.chrome.webview;
const waiting = new Map();
const progressing = new Map();
let lastId = 0;

function tell(order, files) {
  if (files) native.postMessageWithAdditionalObjects(order, files);
  else native.postMessage(order);
}

function call(op, args = {}, files) {
  const id = ++lastId;
  const done = new Promise((ok) => waiting.set(id, ok));
  tell({ op, id, ...args }, files);
  done.id = id;
  return done;
}

class Trouble extends Error {
  constructor(status, account, detail) {
    super(detail || "");
    this.status = status;
    this.account = account;
  }
  get text() {
    switch (this.status) {
      case 0: return "Pas de réponse de Google. Vérifie ta connexion.";
      case 460: return "Ce compte doit être autorisé une nouvelle fois.";
      case 461: return "Ce compte doit être reconnecté.";
      case 463: return "Arrêté.";
      case 464: return "Le fichier n'a pas pu être lu ou écrit.";
      case 403: return "Google a refusé cette action.";
      case 404: return "Introuvable : il a peut-être été déplacé.";
      case 429: return "Trop de demandes d'un coup. Attends un instant.";
      default: return this.message || "Google n'a pas pu faire cette action.";
    }
  }
}

// Google limite les demandes simultanées.
let busy = 0;
const line = [];
async function turn(f) {
  if (busy >= 8) await new Promise((ok) => line.push(ok));
  busy++;
  try {
    return await f();
  } finally {
    busy--;
    line.shift()?.();
  }
}

const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));

async function api(account, host, method, path, body, mail) {
  for (let n = 0; ; n++) {
    const text = body === undefined ? null : typeof body === "string" ? body : JSON.stringify(body);
    const r = await turn(() => call("api", { account, host, method, path, body: text, mail: !!mail }));
    if (r.status >= 200 && r.status < 300) return r.body ? JSON.parse(r.body) : {};
    let reason = "";
    try {
      reason = JSON.parse(r.body).error.errors[0].reason;
    } catch {}
    const later = r.status === 429 || r.status >= 500 || /rateLimit/i.test(reason);
    // Un envoi n'est jamais répété : il pourrait partir deux fois.
    if (later && n < 3 && method === "GET") {
      await sleep(600 * 2 ** n);
      continue;
    }
    if (r.status === 460 || r.status === 461) needs(account, r.status);
    throw new Trouble(/rateLimit/i.test(reason) ? 429 : r.status, account);
  }
}

const gmail = (a, method, path, body, mail) => api(a, "mail", method, `/gmail/v1/users/me/${path}`, body, mail);
const gdrive = (a, method, path, body) => api(a, "drive", method, `/drive/v3/${path}`, body);

const query = (o) =>
  Object.entries(o)
    .filter(([, v]) => v !== undefined && v !== "" && v !== null)
    .flatMap(([k, v]) => [].concat(v).map((one) => `${k}=${enc(one)}`))
    .join("&");
const enc = (t) => encodeURIComponent(t).replace(/[!'()*]/g, (c) => "%" + c.charCodeAt(0).toString(16).toUpperCase());

// ---- textes ----------------------------------------------------------------------------------

const TINTS = ["#809ccc", "#d9774a", "#68aa8c", "#a082be", "#ce5c58", "#96a860"];
const tint = (account) => TINTS[Math.max(0, hello.accounts.indexOf(account)) % TINTS.length];
const FACES = ["#5b7db8", "#b8613a", "#4a8a6c", "#8564a6", "#b04a46", "#7a8a45", "#3f8a94", "#a0567c"];
const faceOf = (t) => FACES[[...t].reduce((n, c) => (n * 31 + c.codePointAt(0)) >>> 0, 7) % FACES.length];

function day(ms) {
  const d = new Date(ms), now = new Date();
  const days = Math.round((new Date(now).setHours(0, 0, 0, 0) - new Date(ms).setHours(0, 0, 0, 0)) / 864e5);
  if (days <= 0) return d.toLocaleTimeString("fr", { hour: "2-digit", minute: "2-digit" });
  if (days === 1) return "hier";
  if (d.getFullYear() === now.getFullYear()) return d.toLocaleDateString("fr", { day: "numeric", month: "short" });
  return d.toLocaleDateString("fr");
}
const fullDay = (ms) =>
  new Date(ms).toLocaleString("fr", { weekday: "short", day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });

function weight(n) {
  n = Number(n);
  if (!Number.isFinite(n)) return "";
  for (const u of ["o", "Ko", "Mo", "Go"]) {
    if (n < 1000 || u === "Go") return `${n.toLocaleString("fr", { maximumFractionDigits: n < 10 && u !== "o" ? 1 : 0 })} ${u}`;
    n /= 1024;
  }
}

/// Google écrit « &#39; » dans ses extraits.
function plain(t) {
  return new DOMParser().parseFromString(`<body>${String(t).replace(/</g, "&lt;")}`, "text/html").body.textContent;
}

function bytesOf(b64) {
  const t = atob(b64.replace(/-/g, "+").replace(/_/g, "/"));
  return Uint8Array.from(t, (c) => c.charCodeAt(0));
}
function toBase64(bytes) {
  let t = "";
  for (let i = 0; i < bytes.length; i += 32768) t += String.fromCharCode(...bytes.subarray(i, i + 32768));
  return btoa(t);
}
const utf8 = (t) => new TextEncoder().encode(t);

// ---- messages, menus et fenêtres ---------------------------------------------------------------

/// Message bref, avec une action possible. Rend de quoi le retirer.
function say(text, action, ms = 5000) {
  const e = h("div", { class: "row" }, h("span", { class: "grow" }, text));
  const gone = () => e.remove();
  if (action) e.append(h("button", { class: "edge", onclick: () => (gone(), action[1]()) }, action[0]));
  e.append(tool("close", "Fermer", gone));
  $("#tray").append(e);
  if (ms) setTimeout(gone, ms);
  return gone;
}

function oops(e) {
  if (!(e instanceof Trouble)) console.error(e);
  if (e.status !== 460 && e.status !== 461) say(e.text || "Quelque chose n'a pas marché.");
}

/// Fait une action ; un échec est annoncé, et `undo` remet l'affichage.
async function attempt(f, undo) {
  try {
    return await f();
  } catch (e) {
    undo?.();
    oops(e);
  }
}

function needs(account, status) {
  const n = $("#notice");
  const why =
    status === 460
      ? "a besoin d'un nouvel accord pour lire, ranger et envoyer."
      : "doit être reconnecté.";
  const go = h("button", { class: "main" }, status === 460 ? "Autoriser" : "Reconnecter");
  go.onclick = async () => {
    go.textContent = "Termine dans ton navigateur…";
    go.disabled = true;
    const r = await call("connect", { account });
    n.classList.remove("on");
    if (r.status === 200) {
      hello.accounts = JSON.parse(r.body);
      restart();
    } else {
      say(r.body || "Connexion non terminée.");
      needs(account, status);
    }
  };
  n.replaceChildren(h("span", { class: "grow cut" }, h("b", null, account), " ", why), go);
  n.classList.add("on");
}

function menu(at, entries) {
  $(".menu")?.remove();
  const m = h("div", { class: "menu", role: "menu" });
  for (const e of entries.filter(Boolean)) {
    m.append(
      e === "-"
        ? h("hr")
        : h("button", { role: "menuitem", onclick: () => (m.remove(), e[2]()) }, icon(e[0]), e[1])
    );
  }
  document.body.append(m);
  const r = m.getBoundingClientRect();
  m.style.left = Math.max(6, Math.min(at.clientX, innerWidth - r.width - 6)) + "px";
  m.style.top = Math.max(6, Math.min(at.clientY, innerHeight - r.height - 6)) + "px";
  m.querySelector("button")?.focus();
}
addEventListener("pointerdown", (e) => e.target.closest(".menu") || $(".menu")?.remove(), true);
addEventListener("blur", () => $(".menu")?.remove());

/// Fenêtre par-dessus la page. `close` rend la valeur attendue.
function dialog(cls, build) {
  return new Promise((ok) => {
    const veil = h("div", { class: "veil" });
    const before = document.activeElement;
    const close = (v) => {
      removeEventListener("keydown", key, true);
      veil.remove();
      before?.focus?.();
      ok(v);
    };
    const key = (e) => {
      if (e.key === "Escape" && veil === [...document.querySelectorAll(".veil")].pop()) {
        e.stopPropagation();
        close();
      }
    };
    addEventListener("keydown", key, true);
    veil.addEventListener("pointerdown", (e) => e.target === veil && close());
    const box = h("div", { class: `box ${cls}`, role: "dialog", "aria-modal": "true" });
    veil.append(box);
    document.body.append(veil);
    build(box, close);
    (box.querySelector("[autofocus]") || box.querySelector("button"))?.focus();
  });
}

function ask(title, text, choices) {
  return dialog("", (box, close) => {
    box.append(h("h3", null, title), h("div", { class: "dim" }, text));
    box.append(
      h("div", { class: "end" }, choices.map(([name, value, main]) =>
        h("button", { class: main ? "main" : "edge", autofocus: !!main, onclick: () => close(value) }, name)))
    );
  });
}

function askName(title, value, button) {
  return dialog("", (box, close) => {
    const input = h("input", { autofocus: true, value, maxlength: "200", "aria-label": title });
    const go = () => input.value.trim() && close(input.value.trim());
    input.addEventListener("keydown", (e) => e.key === "Enter" && go());
    box.append(h("h3", null, title), input);
    box.append(h("div", { class: "end" }, h("button", { class: "edge", onclick: () => close() }, "Annuler"), h("button", { class: "main", onclick: go }, button)));
    // Le nom seul est choisi, pas l'extension.
    setTimeout(() => input.setSelectionRange(0, value.lastIndexOf(".") > 0 ? value.lastIndexOf(".") : value.length));
  });
}

/// Suivi d'un envoi ou d'un téléchargement.
function follow(title, job) {
  const fill = h("i", { style: "width:0" });
  const note = h("div", { class: "dim cut", style: "font-size:12px" }, "En cours…");
  const end = h("div", { class: "row" });
  const card = h("div", null, h("div", { class: "row" }, h("b", { class: "grow cut" }, title), tool("close", "Arrêter", () => tell({ op: "cancel", id: job.id }))), note, h("div", { class: "bar" }, fill), end);
  $("#tray").append(card);
  progressing.set(job.id, (done, total) => {
    fill.style.width = total ? `${Math.min(100, (done / total) * 100)}%` : "100%";
    note.textContent = total ? `${weight(done)} sur ${weight(total)}` : weight(done);
  });
  return job.then((r) => {
    progressing.delete(job.id);
    card.remove();
    return r;
  });
}

async function download(account, path, name, attachment) {
  const r = await follow(name, call("download", { account, path, name, attachment: !!attachment }));
  if (r.status !== 200) return oops(new Trouble(r.status, account));
  const to = r.body;
  const e = h("div", null,
    h("div", { class: "row" }, h("b", { class: "grow cut" }, to.split("\\").pop()), tool("close", "Fermer", () => e.remove())),
    h("div", { class: "row", style: "margin-top:6px" },
      h("button", { class: "edge", onclick: () => tell({ op: "open", path: to }) }, "Ouvrir"),
      h("button", { class: "edge", onclick: () => tell({ op: "reveal", path: to }) }, "Voir dans le dossier")));
  $("#tray").append(e);
  setTimeout(() => e.remove(), 12000);
}

/// Montre une image, un PDF, un texte, un son ou une vidéo. `load` rend les octets.
function preview(name, mime, load, extra) {
  let url = "";
  return dialog("see", (box, close) => {
    const pane = h("div", { class: "pane" }, h("div", { class: "dim" }, "Chargement…"));
    box.append(h("div", { class: "row" }, h("h3", { class: "grow cut" }, name), extra, tool("close", "Fermer", () => close())), pane);
    load().then(
      (bytes) => {
        if (mime.startsWith("text/") || mime === "application/json") {
          return pane.replaceChildren(h("pre", null, new TextDecoder().decode(bytes.subarray(0, 400000))));
        }
        // Fermé pendant le chargement : rien à garder.
        if (!box.isConnected) return;
        url = URL.createObjectURL(new Blob([bytes], { type: mime }));
        const tag = mime === "application/pdf" ? "iframe" : mime.startsWith("video/") ? "video" : mime.startsWith("audio/") ? "audio" : "img";
        pane.replaceChildren(h(tag, { src: url, controls: tag !== "img" && tag !== "iframe", title: name, alt: tag === "img" ? name : null }));
      },
      (e) => pane.replaceChildren(h("div", { class: "dim" }, e.text || "Aperçu impossible."))
    );
  }).then(() => url && URL.revokeObjectURL(url));
}
// Un SVG peut contenir des scripts : il n'est pas montré.
const viewable = (mime) => /^(image\/(png|jpe?g|gif|webp|bmp|avif)|application\/pdf|application\/json|text\/|video\/(mp4|webm)|audio\/)/.test(mime);

function copyText(t) {
  const box = h("textarea", { style: "position:fixed;opacity:0" });
  box.value = t;
  document.body.append(box);
  box.select();
  document.execCommand("copy");
  box.remove();
  say("Lien copié", null, 2500);
}

/// Appelle `more` quand la fin de la liste approche.
function endless(box, more) {
  box.addEventListener("scroll", () => box.scrollTop + box.clientHeight > box.scrollHeight - 500 && more());
}

function pickAccount(all, now, change) {
  const s = h("select", { "aria-label": "Compte", style: "max-width:250px" });
  if (all && hello.accounts.length > 1) s.append(h("option", { value: "" }, "Tous les comptes"));
  for (const a of hello.accounts) s.append(h("option", { value: a }, a));
  s.value = now;
  s.onchange = () => change(s.value);
  return s;
}

function search(label, value, go) {
  const input = h("input", { type: "search", placeholder: label, "aria-label": label, value, id: "find" });
  let wait;
  input.addEventListener("input", () => {
    clearTimeout(wait);
    wait = setTimeout(() => go(input.value.trim()), 450);
  });
  return h("div", { class: "find" }, icon("find"), input);
}

// ---- départ ------------------------------------------------------------------------------------

let hello = { accounts: [], mode: "" };
/// Rempli par la fenêtre affichée : { start, open, closing, key }.
let page = null;
const changed = () => tell({ op: "changed" });

function restart(target) {
  $("#side").replaceChildren();
  $("#top").replaceChildren();
  if (!hello.accounts.length) {
    const go = h("button", { class: "main" }, "Connecter Google");
    go.onclick = async () => {
      go.disabled = true;
      go.textContent = "Termine dans ton navigateur…";
      const r = await call("connect", { account: "" });
      if (r.status === 200) hello.accounts = JSON.parse(r.body);
      else say(r.body || "Connexion non terminée.");
      restart(target);
    };
    $("#view").replaceChildren(h("div", { class: "empty" }, h("p", null, "Ajoute ton compte Google pour commencer."), go));
    return;
  }
  page.start(target);
}

function hear(m) {
  if (typeof m.id === "number" && m.event === undefined) {
    waiting.get(m.id)?.(m);
    waiting.delete(m.id);
  } else if (m.event === "progress") progressing.get(m.id)?.(m.done, m.total);
  else if (m.event === "open") page?.open?.(m.target);
  else if (m.event === "closing") closing();
}

async function closing() {
  if ((await page?.closing?.()) !== false) tell({ op: "close" });
  else tell({ op: "hello", id: 0 });
}

native.addEventListener("message", (e) => hear(e.data));
addEventListener("keydown", (e) => {
  // Recharger effacerait la page.
  if (e.key === "F5" || (e.ctrlKey && /^[rp]$/i.test(e.key))) e.preventDefault();
  if (e.key === "Escape" && $(".menu")) return $(".menu").remove();
  if ($(".veil") || e.target.closest?.("input,textarea,select,[contenteditable]")) return;
  if (e.key === "/" || (e.ctrlKey && e.key === "f")) {
    e.preventDefault();
    $("#find")?.focus();
  } else page?.key?.(e);
});

window.addEventListener("load", async () => {
  hello = JSON.parse((await call("hello")).body);
  document.documentElement.classList.toggle("light", hello.light);
  document.documentElement.style.setProperty("--accent", hello.accent);
  page = hello.mode === "drive" ? drive : mails;
  restart(hello.target);
});
