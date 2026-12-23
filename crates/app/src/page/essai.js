"use strict";
// Faux Google, avec des données inventées, pour essayer la page dans un navigateur.
// Ce fichier n'entre jamais dans Lucarne : voir tools/essai-page.ps1.

(() => {
  const mode = window.ESSAI.includes("drive") ? "drive" : "mails";
  const accounts = ["camille@exemple.fr", "atelier@exemple.fr"];
  const b64 = (t) => btoa(String.fromCharCode(...new TextEncoder().encode(t)));
  const url64 = (t) => b64(t).replace(/\+/g, "-").replace(/\//g, "_");
  const H = 36e5;

  const texts = [
    ["Léa Martin", "lea@exemple.fr", "Week-end à la mer", "On part samedi matin vers 9 h ? J'ai trouvé une petite maison près du port.", 0.4, ["INBOX", "UNREAD"], 0],
    ["Atelier Nord", "contact@exemple.com", "Ta commande est prête", "Tu peux passer la chercher jusqu'à vendredi, 18 h.", 2, ["INBOX", "UNREAD"], 0],
    ["Hugo Petit", "hugo@exemple.fr", "Photos de la rando", "Voilà les photos de dimanche, il y en a de très belles !", 5, ["INBOX", "STARRED"], 0],
    ["Médiathèque", "info@exemple.org", "Deux livres à rendre", "Tes livres sont à rendre avant le 30 décembre.", 9, ["INBOX"], 1],
    ["Nina Robert", "nina@exemple.fr", "Devis pour la terrasse", "Bonjour, vous trouverez le devis en pièce jointe.", 27, ["INBOX", "UNREAD"], 1],
    ["Club de grimpe", "club@exemple.org", "Horaires des vacances", "La salle ferme à 20 h pendant les fêtes.", 50, ["INBOX"], 0],
  ];
  const mails = new Map();
  let serial = 1;
  const parts = (html, text, files = []) => ({
    mimeType: "multipart/mixed",
    parts: [
      { mimeType: "multipart/alternative", parts: [
        { mimeType: "text/plain", headers: [], body: { data: url64(text) } },
        { mimeType: "text/html", headers: [{ name: "Content-Type", value: "text/html; charset=UTF-8" }], body: { data: url64(html) } },
      ] },
      ...files,
    ],
  });
  const add = (account, [name, mail, subject, text, hours, labels], extra = {}) => {
    const id = `m${serial++}`;
    const html = extra.html || `<p>Bonjour Camille,</p><p>${text}</p><p>À bientôt,<br>${name}</p>`;
    const payload = parts(html, text, extra.files);
    payload.headers = [["From", `${name} <${mail}>`], ["To", account], ["Subject", subject], ["Message-ID", `<${id}@exemple.fr>`]].map(([n, v]) => ({ name: n, value: v }));
    mails.set(id, { account, id, messages: [{ id, threadId: id, labelIds: [...labels], snippet: text.replace(/'/g, "&#39;"), internalDate: String(Date.now() - hours * H), payload }] });
    return id;
  };
  for (const t of texts) {
    const extra = {};
    if (t[2] === "Ta commande est prête")
      extra.html = `<style>.b{background:#24594a;color:#fff;padding:26px;border-radius:12px}</style><div class="b"><h1 style="margin:0">Ta commande est prête</h1><p>${t[3]}</p></div><img src="https://exemple.com/suivi.gif" onerror="parent.PIRATE=1" width="1"><script>parent.PIRATE=2</scr` + `ipt><p><a href="https://exemple.com/commande" onclick="parent.PIRATE=3">Voir ma commande</a> <a href="javascript:parent.PIRATE=4">piège</a></p>`;
    if (t[2] === "Devis pour la terrasse") extra.files = [{ filename: "Devis terrasse.txt", mimeType: "text/plain", headers: [], body: { attachmentId: "a1", size: 48200 } }];
    add(accounts[t[6]], t, extra);
  }
  for (let i = 0; i < 40; i++) add(accounts[i % 2], ["Journal du quartier", "journal@exemple.org", `Lettre n° ${120 - i}`, "Les nouvelles de la semaine près de chez toi.", 70 + i * 24, ["INBOX"]]);
  add(accounts[0], ["Loterie", "gagne@exemple.net", "Tu as gagné !!!", "Clique vite ici.", 30, ["SPAM"]]);
  const drafts = new Map();

  const FOLDER = "application/vnd.google-apps.folder";
  const can = { canEdit: true, canTrash: true, canAddChildren: true, canDownload: true };
  const files = [];
  const file = (name, mimeType, parent, hours, size, more = {}) => {
    const f = { id: `f${serial++}`, name, mimeType, parents: [parent], modifiedTime: new Date(Date.now() - hours * H).toISOString(), size: size ? String(size) : undefined, starred: false, trashed: false, webViewLink: "https://drive.google.com/file/exemple", capabilities: can, ...more };
    files.push(f);
    return f.id;
  };
  const photos = file("Photos", FOLDER, "vrai-root", 40);
  const house = file("Maison", FOLDER, "vrai-root", 90, 0, { starred: true });
  file("Travaux", FOLDER, house, 100);
  file("Recettes", FOLDER, "vrai-root", 200);
  file("Budget 2027", "application/vnd.google-apps.spreadsheet", "vrai-root", 3);
  file("Plan de la terrasse.pdf", "application/pdf", "vrai-root", 20, 1840000, { starred: true });
  file("Notes de voyage.txt", "text/plain", "vrai-root", 28, 2300);
  file("Lettre au propriétaire", "application/vnd.google-apps.document", "vrai-root", 60);
  file("Anniversaire.mp4", "video/mp4", "vrai-root", 300, 84000000);
  for (let i = 1; i < 6; i++) file(`Rando ${i}.jpg`, "image/jpeg", photos, 30 + i, 3100000);
  file("Vieille facture.pdf", "application/pdf", "vrai-root", 900, 90000, { trashed: true });

  const log = [];
  const ok = (o) => ({ status: 200, body: JSON.stringify(o) });
  const no = (status) => ({ status, body: "{}" });

  function mailApi(account, method, path, body) {
    const [route, q] = path.split("?");
    const a = new URLSearchParams(q);
    const way = route.replace("/upload", "").replace("/gmail/v1/users/me/", "").split("/");
    const all = [...mails.values()].filter((t) => t.account === account);
    const labels = (t) => new Set(t.messages.flatMap((m) => m.labelIds));
    if (way[0] === "labels") {
      if (way[1]) return ok({ id: "INBOX", threadsUnread: all.filter((t) => labels(t).has("INBOX") && labels(t).has("UNREAD")).length });
      return ok({ labels: [{ id: "INBOX", name: "INBOX", type: "system" }, { id: "L1", name: "Maison", type: "user" }] });
    }
    if (way[0] === "threads" && !way[1]) {
      const label = a.get("labelIds"), word = (a.get("q") || "").toLowerCase();
      const found = all
        .filter((t) => (label ? labels(t).has(label) : true) && (a.get("includeSpamTrash") || !(labels(t).has("SPAM") || labels(t).has("TRASH"))))
        .filter((t) => JSON.stringify(t.messages.map((m) => [m.snippet, m.payload.headers])).toLowerCase().includes(word));
      const at = Number(a.get("pageToken") || 0), n = 12;
      return ok({ threads: found.slice(at, at + n).map((t) => ({ id: t.id })), nextPageToken: at + n < found.length ? String(at + n) : undefined });
    }
    if (way[0] === "threads") {
      const t = mails.get(way[1]);
      if (!t || t.account !== account) return no(404);
      for (const m of t.messages) {
        const set = new Set(m.labelIds);
        if (way[2] === "modify") {
          (body.removeLabelIds || []).forEach((l) => set.delete(l));
          (body.addLabelIds || []).forEach((l) => set.add(l));
        }
        if (way[2] === "trash") set.add("TRASH");
        if (way[2] === "untrash") set.delete("TRASH");
        m.labelIds = [...set];
      }
      return ok({ id: t.id, messages: t.messages });
    }
    if (way[0] === "messages" && way[2] === "attachments") return ok({ data: url64("Terrasse en bois, 18 m² : 2 450 euros.\nPose comprise.") });
    if (way[0] === "messages" && way[1] === "send") return ok({ id: "envoye" });
    if (way[0] === "messages" && way[2] === "trash") {
      drafts.forEach((d, k) => d.message.id === way[1] && drafts.delete(k));
      return ok({});
    }
    if (way[0] === "drafts") {
      if (method === "POST") {
        const id = add(account, ["Camille", account, "Brouillon d'essai", "Texte gardé", 0, ["DRAFT"]]);
        drafts.set(`d${id}`, { id: `d${id}`, account, message: mails.get(id).messages[0] });
        return ok({ id: `d${id}` });
      }
      if (way[1]) return drafts.has(way[1]) ? ok(drafts.get(way[1])) : no(404);
      return ok({ drafts: [...drafts.values()].filter((d) => d.account === account).map((d) => ({ id: d.id, message: { id: d.message.id, threadId: d.message.threadId } })) });
    }
    return no(404);
  }

  const real = (id) => (id === "root" ? "vrai-root" : id);
  function driveApi(account, method, path, body) {
    const [route, q] = path.split("?");
    const a = new URLSearchParams(q);
    const id = route.split("/")[4];
    if (route.endsWith("/about")) return ok({ storageQuota: { limit: "16106127360", usage: account === accounts[0] ? "7300000000" : "1200000000" } });
    if (!id && method === "POST") {
      const f = files.find((x) => x.id === file(body.name, body.mimeType, real(body.parents[0]), 0));
      return ok(f);
    }
    if (!id) {
      const w = a.get("q");
      const parent = /'([^']+)' in parents/.exec(w)?.[1], name = /name contains '([^']*)'/.exec(w)?.[1];
      const mine = account === accounts[0] ? files : [];
      const found = mine
        .filter((f) => f.trashed === w.includes("trashed=true"))
        .filter((f) => (parent ? f.parents.includes(real(parent)) : true))
        .filter((f) => (name ? f.name.toLowerCase().includes(name.toLowerCase()) : true))
        .filter((f) => (w.includes(`mimeType='${FOLDER}'`) ? f.mimeType === FOLDER : w.includes(`mimeType!='${FOLDER}'`) ? f.mimeType !== FOLDER : true))
        .filter((f) => (w.includes("starred=true") ? f.starred : !w.includes("sharedWithMe")));
      return ok({ files: found.sort((x, y) => (y.mimeType === FOLDER) - (x.mimeType === FOLDER) || x.name.localeCompare(y.name)) });
    }
    const f = files.find((x) => x.id === id);
    if (!f) return no(404);
    if (method === "PATCH") {
      Object.assign(f, body);
      const gone = (a.get("removeParents") || "").split(",").map(real);
      if (a.get("addParents")) f.parents = [...f.parents.filter((p) => !gone.includes(p)), real(a.get("addParents"))];
    }
    return ok(f);
  }

  const heard = [];
  const reply = (m) => setTimeout(() => heard.forEach((f) => f({ data: m })), 60);
  async function serve(o, given) {
    log.push(o);
    switch (o.op) {
      case "hello":
        return { status: 200, body: JSON.stringify({ mode, accounts, target: { account: "", item: "", files: [] }, light: window.ESSAI.includes("clair"), accent: "#d9774a" }) };
      case "api":
        if (window.PANNE) return no(window.PANNE);
        return (o.host === "mail" ? mailApi : driveApi)(o.account, o.method, o.path, o.body && !o.mail ? JSON.parse(o.body) : {});
      case "data":
        return { status: 200, body: b64("Jour 1 : arrivée au port.\nJour 2 : balade sur la côte.") };
      case "dropped":
        return ok([...given].map((f) => ({ path: `C:\\essai\\${f.name}`, name: f.name, size: f.size, folder: false })));
      case "upload":
        for (let i = 1; i <= 10; i++) {
          await new Promise((r) => setTimeout(r, 120));
          reply({ event: "progress", id: o.id, done: i * 4e5, total: 4e6 });
        }
        for (const p of o.files) file(p.split("\\").pop(), "image/jpeg", real(o.parent), 0, 4e6);
        return no(200);
      case "download":
        return { status: 200, body: `C:\\Essai\\Téléchargements\\${o.name}` };
      case "connect":
        window.PANNE = 0;
        return ok(accounts);
    }
  }
  // Dans la vraie fenêtre, les fichiers lâchés et la fermeture passent par le vrai programme.
  const host = window.chrome?.webview?.postMessage ? window.chrome.webview : null;
  host?.addEventListener("message", (e) => (e.data.event ? reply(e.data) : e.data.id === 0 || log.some((o) => o.id === e.data.id && o.op === "dropped") ? reply(e.data) : null));
  host?.postMessage({ op: "hello", id: 1e6 });
  const real2 = (o, given) => {
    log.push(o);
    if (given) host.postMessageWithAdditionalObjects(o, given);
    else host.postMessage(o);
  };
  const post = (o, given) => host && ["dropped", "close", "browse"].includes(o.op) ? real2(o, given) : serve(structuredClone(o), given).then((r) => r && o.id && reply({ id: o.id, ...r }));
  window.lucarneEssai = { log, mails, files, hear: reply, postMessage: post, postMessageWithAdditionalObjects: post, addEventListener: (_, f) => heard.push(f) };
})();
