// Fenêtre Mails : dossiers, conversations, lecture et écriture.

const FOLDERS = [
  ["INBOX", "Réception", "inbox"],
  ["STARRED", "Favoris", "star"],
  ["SENT", "Envoyés", "send"],
  ["DRAFT", "Brouillons", "draft"],
  ["", "Tous les mails", "all"],
  ["SPAM", "Spam", "spam"],
  ["TRASH", "Corbeille", "trash"],
];

const mails = (() => {
  const S = { account: "", folder: "INBOX", q: "", items: [], next: {}, open: null, picked: new Set(), labels: [], unread: 0, round: 0, loading: false };
  const people = new Map();
  let pending = null; // envoi qui peut encore être annulé
  let writing = null;

  const key = (t) => `${t.account} ${t.id}`;
  const accounts = () => (S.account ? [S.account] : hello.accounts);

  function meet(text) {
    for (const p of addresses(text)) {
      if (!people.has(p.mail)) {
        people.set(p.mail, p);
        $("#people").append(h("option", { value: p.name ? `${p.name} <${p.mail}>` : p.mail }));
      }
    }
  }

  // ---- liste ---------------------------------------------------------------------------------

  function start(target) {
    if (!hello.accounts.includes(S.account)) S.account = "";
    side();
    top();
    reload();
    if (target) open(target);
  }

  function open(target) {
    if (target?.item) show({ account: target.account, id: target.item, subject: "", labels: new Set() });
  }

  function side() {
    const go = (folder) => () => {
      S.folder = folder;
      S.q = "";
      S.open = null;
      side();
      top();
      reload();
    };
    const nav = ([id, name, i]) =>
      h("button", { class: `nav ${S.folder === id && !S.q ? "on" : ""}`, title: name, onclick: go(id) }, icon(i), h("span", { class: "cut" }, name), id === "INBOX" && S.unread ? h("b", null, String(S.unread)) : null);
    $("#side").replaceChildren(
      h("h1", null, "Mails"),
      h("button", { class: "main", onclick: () => compose({}) }, icon("write"), h("span", null, "Nouveau mail")),
      ...FOLDERS.map(nav),
      ...(S.labels.length ? [h("div", { class: "part" }, "Libellés"), h("div", { class: "scroll" }, S.labels.map((l) => nav([l.id, l.name, "tag"])))] : [])
    );
  }

  function top() {
    $("#top").replaceChildren(
      search("Rechercher dans les mails", S.q, (q) => {
        if (q === S.q) return;
        S.q = q;
        S.open = null;
        side();
        reload();
      }),
      h("div", { class: "grow" }),
      pickAccount(true, S.account, (a) => {
        S.account = a;
        S.open = null;
        if (![...FOLDERS].some((f) => f[0] === S.folder)) S.folder = "INBOX";
        reload();
      }),
      tool("reload", "Actualiser", () => reload())
    );
  }

  async function reload() {
    S.round++;
    S.items = [];
    S.picked.clear();
    S.next = Object.fromEntries(accounts().map((a) => [a, ""]));
    S.loading = false;
    frame();
    counts();
    await more();
  }

  /// Non lus de la réception, et libellés quand un seul compte est montré.
  async function counts() {
    const round = S.round;
    const all = await Promise.all(accounts().map((a) => gmail(a, "GET", "labels/INBOX").catch(() => ({}))));
    let labels = [];
    if (accounts().length === 1) {
      const r = await gmail(accounts()[0], "GET", "labels").catch(() => ({}));
      labels = (r.labels || []).filter((l) => l.type === "user").sort((a, b) => a.name.localeCompare(b.name, "fr"));
    }
    if (round !== S.round) return;
    S.unread = all.reduce((n, r) => n + (r.threadsUnread || 0), 0);
    S.labels = labels;
    side();
  }

  async function page1(a) {
    const spam = S.folder === "SPAM" || S.folder === "TRASH";
    if (S.folder === "DRAFT" && !S.q) {
      const r = await gmail(a, "GET", "drafts?" + query({ maxResults: 25, pageToken: S.next[a] }));
      const all = (r.drafts || []).map((d) => ({ id: d.message.threadId, draft: d.id }));
      return [all, r.nextPageToken];
    }
    const r = await gmail(a, "GET", "threads?" + query({ maxResults: 25, pageToken: S.next[a], q: S.q, labelIds: S.q ? "" : S.folder, includeSpamTrash: spam && !S.q ? "true" : "" }));
    return [r.threads || [], r.nextPageToken];
  }

  async function more() {
    const left = Object.keys(S.next);
    if (S.loading || !left.length) return;
    S.loading = true;
    const round = S.round;
    rows();
    await Promise.all(
      left.map(async (a) => {
        try {
          const [all, next] = await page1(a);
          const got = await Promise.all(all.map((t) => meta(a, t).catch(() => null)));
          if (round !== S.round) return;
          const known = new Set(S.items.map(key));
          S.items.push(...got.filter((t) => t && !known.has(key(t))));
          S.items.sort((x, y) => y.at - x.at);
          if (next) S.next[a] = next;
          else delete S.next[a];
        } catch (e) {
          if (round !== S.round) return;
          delete S.next[a];
          oops(e);
        }
      })
    );
    if (round !== S.round) return;
    S.loading = false;
    rows();
  }

  async function meta(account, { id, draft }) {
    const head = { format: "metadata", metadataHeaders: ["From", "To", "Subject"] };
    return summary(account, await gmail(account, "GET", `threads/${id}?` + query(head)), draft);
  }

  function summary(account, t, draft) {
    const all = t.messages || [];
    const last = all[all.length - 1];
    if (!last) return null;
    const names = all.map((m) => {
      const from = addresses(header(m, "From"))[0];
      meet(header(m, "From"));
      if (m.labelIds?.includes("DRAFT")) return "Brouillon";
      if (from?.mail === account) return S.folder === "SENT" ? `À : ${(addresses(header(m, "To"))[0] || {}).name || header(m, "To")}` : "moi";
      return from?.name || from?.mail || "Inconnu";
    });
    return {
      account,
      id: t.id,
      draft,
      who: [...new Set(names)].slice(-3).join(", "),
      face: names.find((n) => n !== "moi" && n !== "Brouillon") || names[0],
      count: all.length,
      subject: header(all[0], "Subject") || "(sans objet)",
      snippet: plain(last.snippet || ""),
      at: Number(last.internalDate),
      labels: new Set(all.flatMap((m) => m.labelIds || [])),
    };
  }

  function frame() {
    const list = h("div", { id: "rows", class: "scroll" });
    endless(list, more);
    $("#view").replaceChildren(
      h("div", { class: `mail ${S.open ? "" : "alone"}` }, h("section", { id: "list", "aria-label": "Conversations" }, h("div", { id: "tools", class: "row" }), list), S.open ? h("section", { id: "read" }) : null)
    );
    rows();
  }

  function rows() {
    const list = $("#rows");
    if (!list) return;
    bulk();
    const at = list.scrollTop;
    const all = S.items.map(row);
    if (S.loading) all.push(h("div", { class: "wait" }));
    else if (!all.length) all.push(h("div", { class: "empty" }, S.q ? "Aucun mail trouvé." : "Rien ici."));
    list.replaceChildren(...all);
    list.scrollTop = at;
    // Une grande fenêtre montre plus d'une page.
    if (!S.loading && list.scrollHeight <= list.clientHeight + 200) more();
  }

  function row(t) {
    const unread = t.labels.has("UNREAD");
    const many = !S.account && hello.accounts.length > 1;
    const pick = S.picked.has(key(t));
    const e = h(
      "div",
      {
        class: `item ${unread ? "new" : ""} ${S.open && key(S.open) === key(t) ? "on" : ""}`,
        tabindex: "0",
        title: many ? t.account : null,
        style: many ? `border-left-color:${tint(t.account)}` : null,
        onclick: () => choose(t),
        onkeydown: (ev) => ev.key === "Enter" && ev.target === e && choose(t),
        oncontextmenu: (ev) => (ev.preventDefault(), menu(ev, entries(t))),
      },
      h("button", { class: `face ${pick ? "pick" : ""}`, title: "Choisir", "aria-label": "Choisir", "aria-pressed": String(pick), style: `background:${faceOf(t.face)}`, onclick: stop(() => toggle(t)) }, pick ? icon("check") : t.face.replace(/[^\p{L}\p{N}]/gu, "").charAt(0).toUpperCase() || "?"),
      h("div", { style: "min-width:0" },
        h("div", { class: "row" }, h("span", { class: "who cut grow" }, t.who, t.count > 1 ? h("span", { class: "dim" }, `  ${t.count}`) : null), t.labels.has("STARRED") ? h("span", { class: "flag" }, icon("star")) : null, h("span", { class: "when" }, day(t.at))),
        h("div", { class: "what cut" }, t.subject),
        h("div", { class: "cut dim" }, t.snippet)
      ),
      h("div", { class: "do" },
        tool("star", t.labels.has("STARRED") ? "Retirer des favoris" : "Mettre en favori", stop(() => star(t)), `star ${t.labels.has("STARRED") ? "on" : ""}`),
        S.folder === "INBOX" ? tool("archive", "Archiver", stop(() => remove([t], "archive"))) : null,
        tool("unread", unread ? "Marquer comme lu" : "Marquer comme non lu", stop(() => mark([t], !unread))),
        tool("trash", S.folder === "TRASH" ? "Remettre en réception" : "Supprimer", stop(() => remove([t], S.folder === "TRASH" ? "restore" : "trash")))
      )
    );
    return e;
  }

  const entries = (t) => [
    ["mail", "Ouvrir", () => choose(t)],
    ["star", t.labels.has("STARRED") ? "Retirer des favoris" : "Mettre en favori", () => star(t)],
    ["unread", t.labels.has("UNREAD") ? "Marquer comme lu" : "Marquer comme non lu", () => mark([t], !t.labels.has("UNREAD"))],
    "-",
    t.labels.has("INBOX") && ["archive", "Archiver", () => remove([t], "archive")],
    S.folder === "SPAM" ? ["inbox", "Ce n'est pas du spam", () => remove([t], "ham")] : ["spam", "Signaler comme spam", () => remove([t], "spam")],
    S.folder === "TRASH" ? ["inbox", "Remettre en réception", () => remove([t], "restore")] : ["trash", "Supprimer", () => remove([t], "trash")],
    "-",
    ["open", "Ouvrir dans Gmail", () => tell({ op: "browse", url: `https://mail.google.com/mail/u/?authuser=${enc(t.account)}#all/${t.id}` })],
  ];

  function toggle(t) {
    const k = key(t);
    if (!S.picked.delete(k)) S.picked.add(k);
    rows();
  }

  function bulk() {
    const all = S.items.filter((t) => S.picked.has(key(t)));
    const name = S.q ? `Recherche : ${S.q}` : [...FOLDERS, ...S.labels.map((l) => [l.id, l.name])].find((f) => f[0] === S.folder)?.[1] || "";
    const done = (f) => () => (S.picked.clear(), f());
    $("#tools").replaceChildren(
      ...(all.length
        ? [
            tool("close", "Annuler le choix", done(rows)),
            h("b", { class: "grow" }, `${all.length} choisi${all.length > 1 ? "s" : ""}`),
            tool("archive", "Archiver", done(() => remove(all, "archive"))),
            tool("unread", "Marquer comme lu ou non lu", done(() => mark(all, !all.some((t) => t.labels.has("UNREAD"))))),
            tool("spam", "Signaler comme spam", done(() => remove(all, "spam"))),
            tool("trash", "Supprimer", done(() => remove(all, "trash"))),
          ]
        : [h("b", { class: "grow cut", style: "padding-left:8px" }, name)])
    );
  }

  // ---- actions -------------------------------------------------------------------------------

  const modify = (t, add, take) => gmail(t.account, "POST", `threads/${t.id}/modify`, { addLabelIds: add, removeLabelIds: take });

  async function star(t) {
    const on = !t.labels.has("STARRED");
    const set = (v) => {
      v ? t.labels.add("STARRED") : t.labels.delete("STARRED");
      rows();
      if (S.open && key(S.open) === key(t)) bar();
    };
    set(on);
    await attempt(() => modify(t, on ? ["STARRED"] : [], on ? [] : ["STARRED"]), () => set(!on));
    changed();
  }

  async function mark(all, unread) {
    const set = (v) => {
      for (const t of all) {
        if (v !== t.labels.has("UNREAD") && t.labels.has("INBOX")) S.unread = Math.max(0, S.unread + (v ? 1 : -1));
        v ? t.labels.add("UNREAD") : t.labels.delete("UNREAD");
      }
      rows();
      side();
    };
    set(unread);
    await attempt(() => Promise.all(all.map((t) => modify(t, unread ? ["UNREAD"] : [], unread ? [] : ["UNREAD"]))), () => set(!unread));
    changed();
  }

  const MOVES = {
    trash: ["Mis à la corbeille", (t) => gmail(t.account, "POST", `threads/${t.id}/trash`), (t) => gmail(t.account, "POST", `threads/${t.id}/untrash`).then(() => t.labels.has("INBOX") && modify(t, ["INBOX"], []))],
    restore: ["Remis en réception", (t) => gmail(t.account, "POST", `threads/${t.id}/untrash`).then(() => modify(t, ["INBOX"], [])), (t) => gmail(t.account, "POST", `threads/${t.id}/trash`)],
    archive: ["Archivé", (t) => modify(t, [], ["INBOX"]), (t) => modify(t, ["INBOX"], [])],
    spam: ["Signalé comme spam", (t) => modify(t, ["SPAM"], ["INBOX"]), (t) => modify(t, ["INBOX"], ["SPAM"])],
    ham: ["Remis en réception", (t) => modify(t, ["INBOX"], ["SPAM"]), (t) => modify(t, ["SPAM"], ["INBOX"])],
  };

  /// Retire de la liste tout de suite ; « Annuler » remet tout en place.
  async function remove(all, how) {
    const [text, go, undo] = MOVES[how];
    const before = S.items;
    const gone = new Set(all.map(key));
    const at = before.findIndex((t) => gone.has(key(t)));
    S.items = before.filter((t) => !gone.has(key(t)));
    const next = S.items[Math.min(at, S.items.length - 1)];
    if (S.open && gone.has(key(S.open))) {
      if (next && at >= 0 && innerWidth > 820) choose(next, true);
      else shut();
    }
    const back = () => {
      S.items = [...S.items.filter((t) => !gone.has(key(t))), ...all.filter((t) => t.at)].sort((x, y) => y.at - x.at);
      rows();
    };
    rows();
    const sent = Promise.all(all.map(go));
    const close = say(all.length > 1 ? `${text} (${all.length})` : text, ["Annuler", () => {
      back();
      attempt(async () => {
        await sent.catch(() => {});
        await Promise.all(all.map(undo));
      }).then(changed);
    }], 8000);
    await attempt(() => sent, () => (close(), back()));
    changed();
    counts();
  }

  // ---- lecture -------------------------------------------------------------------------------

  /// `quiet` : ouvert à la suite d'une suppression, sans le marquer comme lu.
  function choose(t, quiet) {
    if (t.draft) return editDraft(t);
    show(t, quiet);
  }

  function shut() {
    S.open = null;
    const at = $("#rows")?.scrollTop;
    frame();
    if (at) $("#rows").scrollTop = at;
  }

  async function show(t, quiet) {
    const at = $("#rows")?.scrollTop || 0;
    const had = !!S.open && !!$("#read");
    S.open = t;
    if (had) rows();
    else frame();
    $("#rows").scrollTop = at;
    bar();
    $("#read .body")?.remove();
    $("#read").append(h("div", { class: "body scroll" }, h("div", { class: "wait" })));
    let full;
    try {
      full = await gmail(t.account, "GET", `threads/${t.id}?format=full`);
    } catch (e) {
      if (S.open === t) $("#read .body").replaceChildren(h("div", { class: "empty" }, e.text || "Lecture impossible."));
      return;
    }
    if (S.open !== t) return;
    if (!t.at) Object.assign(t, summary(t.account, full));
    const all = (full.messages || []).filter((m) => !m.labelIds?.includes("DRAFT"));
    const first = all.findIndex((m) => m.labelIds?.includes("UNREAD"));
    bar();
    const read = $("#read .body");
    read.replaceChildren(h("h2", null, t.subject), ...all.map((m, i) => message(t, m, i === all.length - 1 || (first >= 0 && i >= first))));
    const last = all[all.length - 1];
    if (last) {
      read.append(h("div", { class: "row" },
        h("button", { class: "edge row", onclick: () => reply(t, last, "one") }, icon("reply"), "Répondre"),
        others(t, last).length ? h("button", { class: "edge row", onclick: () => reply(t, last, "all") }, icon("replyall"), "Répondre à tous") : null,
        h("button", { class: "edge row", onclick: () => reply(t, last, "forward") }, icon("forward"), "Transférer")));
    }
    if (t.labels.has("UNREAD") && !quiet) mark([t], false);
  }

  function bar() {
    const t = S.open;
    const old = $("#read .tools");
    const inTrash = t.labels.has("TRASH");
    const e = h("div", { class: "row tools", style: "padding:6px 10px;border-bottom:1px solid var(--line);min-height:45px;gap:2px" },
      tool("back", "Fermer", shut),
      t.labels.has("INBOX") ? tool("archive", "Archiver", () => remove([t], "archive")) : null,
      inTrash ? tool("inbox", "Remettre en réception", () => remove([t], "restore")) : tool("trash", "Supprimer (Suppr)", () => remove([t], "trash")),
      tool("spam", "Signaler comme spam", () => remove([t], "spam")),
      tool("unread", "Marquer comme non lu", () => (mark([t], true), shut())),
      tool("star", "Favori", () => star(t), `star ${t.labels.has("STARRED") ? "on" : ""}`),
      h("div", { class: "grow" }),
      hello.accounts.length > 1 ? h("span", { class: "dim cut" }, t.account) : null,
      tool("more", "Plus", (ev) => menu(ev, entries(t).slice(1))));
    if (old) {
      old.replaceWith(e);
      return;
    }
    $("#read").replaceChildren(e);
  }

  function message(t, m, wide) {
    const from = addresses(header(m, "From"))[0] || { name: "", mail: "Inconnu" };
    const name = from.name || from.mail;
    const box = h("article", { class: "msg" });
    const draw = () => {
      box.classList.toggle("shut", !wide);
      const head = h("header", { onclick: () => ((wide = !wide), draw()) },
        h("div", { class: "face", style: `background:${faceOf(name)}` }, name.charAt(0).toUpperCase()),
        h("div", { class: "grow" },
          h("div", { class: "cut" }, h("b", null, name), wide && from.name ? h("span", { class: "dim" }, `  ${from.mail}`) : null),
          h("div", { class: "cut dim" }, wide ? `à ${[header(m, "To"), header(m, "Cc")].filter(Boolean).join(", ").replaceAll(t.account, "moi") || "moi"}` : plain(m.snippet || ""))),
        h("span", { class: "dim", style: "flex:none" }, fullDay(Number(m.internalDate))),
        wide ? tool("reply", "Répondre", stop(() => reply(t, m, "one"))) : null);
      box.replaceChildren(head);
      if (wide) content(t, m, box);
    };
    draw();
    return box;
  }

  function content(t, m, box) {
    const parts = flat(m.payload);
    const html = parts.find((p) => p.mimeType === "text/html" && !p.filename);
    const text = parts.find((p) => p.mimeType === "text/plain" && !p.filename);
    const inline = new Map();
    for (const p of parts) {
      const cid = header({ payload: p }, "Content-ID").replace(/[<>]/g, "");
      if (cid && p.mimeType?.startsWith("image/")) inline.set(cid, p);
    }
    const source = html ? partText(html) : "";
    if (html) {
      const clean = tidy(source);
      const hold = h("div");
      const draw = (images) => hold.replaceChildren(sheet(t, m, clean.html, inline, images));
      if (clean.remote) {
        const note = h("div", { class: "note" }, h("span", { class: "grow" }, "Images d'Internet bloquées : elles peuvent prévenir l'expéditeur que tu as lu ce mail."),
          h("button", { class: "edge", onclick: () => (note.remove(), draw(true)) }, "Afficher"));
        box.append(note);
      }
      draw(false);
      box.append(hold);
    } else {
      box.append(h("pre", null, text ? partText(text) : plain(m.snippet || "")));
    }
    const files = parts.filter((p) => p.filename && p.body?.attachmentId && !(html && [...inline].some(([cid, q]) => q === p && source.includes(`cid:${cid}`))));
    if (files.length) {
      box.append(h("div", { class: "files" }, files.map((p) => {
        const path = `/gmail/v1/users/me/messages/${m.id}/attachments/${p.body.attachmentId}`;
        const see = () => preview(p.filename, p.mimeType, () => attachment(t.account, m.id, p.body.attachmentId));
        return h("div", { class: "file" }, icon("clip"),
          h("div", { class: "grow" }, h("div", { class: "cut", title: p.filename }, p.filename), h("div", { class: "dim", style: "font-size:12px" }, weight(p.body.size))),
          viewable(p.mimeType) ? h("button", { class: "edge", onclick: see }, "Voir") : null,
          tool("down", "Télécharger", () => download(t.account, path, p.filename, true)));
      })));
    }
  }

  const attachment = async (a, message, id) => bytesOf((await gmail(a, "GET", `messages/${message}/attachments/${id}`)).data);

  /// Corps d'un mail dans un cadre fermé : aucun script, aucun formulaire, aucune navigation.
  function sheet(t, m, html, inline, images) {
    const f = h("iframe", { sandbox: "allow-same-origin allow-popups allow-popups-to-escape-sandbox", title: "Contenu du mail" });
    const rule = `default-src 'none'; style-src 'unsafe-inline'; img-src data:${images ? " https:" : ""}`;
    f.srcdoc = `<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${rule}"><meta name="referrer" content="no-referrer"><base target="_blank"><style>html{color-scheme:light}body{margin:0;padding:16px 18px;font:14px/1.5 "Segoe UI",sans-serif;color:#1a1b1d;background:#fff;overflow-wrap:anywhere;overflow-y:hidden}img{max-width:100%}${images ? "" : "img[data-far],img:not([src]){display:none}"}</style>${html}`;
    f.addEventListener("load", async () => {
      const d = f.contentDocument;
      if (!d?.body) return;
      const fit = () => {
        f.style.height = "0";
        f.style.height = `${Math.max(40, d.documentElement.scrollHeight + 2)}px`;
      };
      fit();
      new ResizeObserver(fit).observe(f.parentElement);
      d.addEventListener("click", (e) => {
        const a = e.target.closest?.("a[href^='mailto:' i]");
        if (!a) return;
        e.preventDefault();
        compose({ account: t.account, to: decodeURIComponent(a.getAttribute("href").slice(7).split("?")[0]) });
      });
      for (const img of d.images) {
        img.addEventListener("load", fit);
        const p = inline.get((img.getAttribute("data-cid") || "").trim());
        if (!p) continue;
        try {
          const data = p.body.data || (await gmail(t.account, "GET", `messages/${m.id}/attachments/${p.body.attachmentId}`)).data;
          img.src = `data:${p.mimeType};base64,${data.replace(/-/g, "+").replace(/_/g, "/")}`;
        } catch {}
      }
    });
    return f;
  }

  // ---- écriture ------------------------------------------------------------------------------

  const others = (t, m) => addresses([header(m, "From"), header(m, "To"), header(m, "Cc")].join(", ")).filter((p) => !hello.accounts.includes(p.mail)).slice(1);

  function reply(t, m, how) {
    const from = addresses(header(m, "Reply-To") || header(m, "From"));
    const mine = addresses(header(m, "From"))[0]?.mail === t.account;
    const parts = flat(m.payload);
    const html = parts.find((p) => p.mimeType === "text/html" && !p.filename);
    const text = parts.find((p) => p.mimeType === "text/plain" && !p.filename);
    const quoted = html ? tidy(partText(html)).html.replace(/data-cid=/g, "alt=") : `<div style="white-space:pre-wrap">${safe(text ? partText(text) : "")}</div>`;
    const subject = header(m, "Subject");
    const show = (all) => all.map((p) => (p.name ? `${p.name} <${p.mail}>` : p.mail)).join(", ");
    if (how === "forward") {
      const head = ["From", "Date", "Subject", "To"].map((n) => `${{ From: "De", Date: "Date", Subject: "Objet", To: "À" }[n]} : ${safe(header(m, n))}`).join("<br>");
      const files = parts.filter((p) => p.filename && p.body?.attachmentId);
      return compose({
        account: t.account,
        subject: /^(tr|fwd?)\s*:/i.test(subject) ? subject : `Tr : ${subject}`,
        quote: `<div>---------- Message transféré ----------<br>${head}</div><br>${quoted}`,
        later: files.map((p) => ({ name: p.filename, type: p.mimeType, size: p.body.size, load: () => attachment(t.account, m.id, p.body.attachmentId) })),
      });
    }
    const to = mine ? addresses(header(m, "To")) : from;
    const rest = how === "all" ? others(t, m).filter((p) => !to.some((q) => q.mail === p.mail)) : [];
    const id = header(m, "Message-ID");
    compose({
      account: t.account,
      to: show(to),
      cc: show(rest),
      subject: /^re\s*:/i.test(subject) ? subject : `Re: ${subject}`,
      quote: `<div>Le ${safe(new Date(Number(m.internalDate)).toLocaleString("fr"))}, ${safe(from[0]?.name || from[0]?.mail || "")} a écrit :</div><blockquote style="margin:0 0 0 8px;border-left:2px solid #ccc;padding-left:12px">${quoted}</blockquote>`,
      thread: t.id,
      answers: id,
      references: `${header(m, "References")} ${id}`.trim(),
    });
  }

  async function editDraft(t) {
    await attempt(async () => {
      const d = await gmail(t.account, "GET", `drafts/${t.draft}?format=full`);
      const parts = flat(d.message.payload);
      const html = parts.find((p) => p.mimeType === "text/html" && !p.filename);
      const text = parts.find((p) => p.mimeType === "text/plain" && !p.filename);
      compose({
        account: t.account,
        draft: t.draft,
        to: header(d.message, "To"),
        cc: header(d.message, "Cc"),
        bcc: header(d.message, "Bcc"),
        subject: header(d.message, "Subject"),
        thread: t.count > 1 ? t.id : "",
        answers: header(d.message, "In-Reply-To"),
        references: header(d.message, "References"),
        text: html ? tidy(partText(html)).html : safe(text ? partText(text) : "").replace(/\n/g, "<br>"),
        later: parts.filter((p) => p.filename && p.body?.attachmentId).map((p) => ({ name: p.filename, type: p.mimeType, size: p.body.size, load: () => attachment(t.account, d.message.id, p.body.attachmentId) })),
      });
    });
  }

  async function compose(o) {
    if (writing && !(await leave())) return;
    const w = { ...o, files: [...(o.later || [])], dirty: !!o.dirty };
    const field = (name, value, more) => h("input", { value: value || "", "aria-label": name, spellcheck: "false", oninput: touch, ...more });
    const touch = () => (w.dirty = true);
    const from = h("select", { "aria-label": "De", onchange: touch }, hello.accounts.map((a) => h("option", { value: a }, a)));
    from.value = o.account || S.account || hello.accounts[0];
    const to = field("À", o.to, { list: "people" }), cc = field("Cc", o.cc, { list: "people" }), bcc = field("Cci", o.bcc, { list: "people" });
    const subject = h("input", { value: o.subject || "", "aria-label": "Objet", oninput: touch, placeholder: "Objet" });
    const text = h("div", { class: "text", contenteditable: "true", role: "textbox", "aria-multiline": "true", "aria-label": "Message", oninput: touch });
    // Déjà nettoyé par `tidy` ou `safe` ; la règle de la page interdit de toute façon les scripts.
    if (o.text) text.append(...new DOMParser().parseFromString(o.text, "text/html").body.childNodes);
    text.addEventListener("paste", (e) => {
      const files = [...e.clipboardData.files];
      e.preventDefault();
      if (files.length) return add(files);
      document.execCommand("insertText", false, e.clipboardData.getData("text/plain"));
    });
    const chips = h("div", { class: "files", style: "max-height:120px;overflow:auto" });
    const list = () => chips.replaceChildren(...w.files.map((f) => h("div", { class: "file" }, icon("clip"), h("div", { class: "grow" }, h("div", { class: "cut" }, f.name), h("div", { class: "dim", style: "font-size:12px" }, weight(f.size))), tool("close", "Retirer", () => ((w.files = w.files.filter((x) => x !== f)), touch(), list())))));
    const add = (files) => {
      for (const f of files) w.files.push({ name: f.name, type: f.type || "application/octet-stream", size: f.size, load: async () => new Uint8Array(await f.arrayBuffer()) });
      if (w.files.reduce((n, f) => n + f.size, 0) > 24e6) say("Gmail refuse plus de 25 Mo. Passe plutôt par le Drive.");
      touch();
      list();
    };
    const input = h("input", { type: "file", multiple: true, style: "display:none", onchange: () => (add([...input.files]), (input.value = "")) });
    const style = (name, label, cmd) => {
      const b = tool(name, label, () => (document.execCommand(cmd), text.focus()));
      b.addEventListener("mousedown", (e) => e.preventDefault());
      return b;
    };
    const extra = h("div", null, h("div", { class: "line" }, h("label", null, "Cc"), cc), h("div", { class: "line" }, h("label", null, "Cci"), bcc));
    extra.hidden = !o.cc && !o.bcc;
    const box = h("section", { id: "write", role: "dialog", "aria-label": "Nouveau mail" },
      h("header", { ondblclick: () => box.classList.toggle("small") }, h("span", { class: "grow cut" }, o.answers ? "Réponse" : "Nouveau mail"), tool("min", "Réduire", () => box.classList.toggle("small")), tool("close", "Fermer", () => leave())),
      hello.accounts.length > 1 ? h("div", { class: "line" }, h("label", null, "De"), from) : null,
      h("div", { class: "line" }, h("label", null, "À"), to, h("button", { onclick: () => (extra.hidden = !extra.hidden) }, "Cc Cci")),
      extra,
      h("div", { class: "line" }, subject),
      text,
      o.quote ? h("button", { class: "dim", style: "align-self:flex-start;margin:0 12px 6px", onclick: (e) => {
        text.append(h("br"), ...new DOMParser().parseFromString(o.quote, "text/html").body.childNodes);
        w.quote = "";
        e.currentTarget.remove();
      } }, "··· Montrer le message d'origine (il sera joint)") : null,
      chips,
      h("footer", null, h("button", { class: "main", onclick: () => go() }, "Envoyer"), tool("clip", "Joindre des fichiers", () => input.click()), style("bold", "Gras", "bold"), style("italic", "Italique", "italic"), style("bullets", "Liste", "insertUnorderedList"), h("div", { class: "grow" }), tool("trash", "Jeter", async () => {
        if (!w.dirty || (await ask("Jeter ce mail ?", "Le texte sera perdu.", [["Annuler", false], ["Jeter", true, true]]))) drop(w);
      })),
      input);
    w.read = async () => ({
      from: from.value,
      to: to.value,
      cc: cc.value,
      bcc: bcc.value,
      subject: subject.value,
      html: body(text) + (w.quote ? `<br><br>${w.quote}` : ""),
      text: text.innerText,
      answers: w.answers,
      references: w.references,
      files: await Promise.all(w.files.map(async (f) => ({ name: f.name, type: f.type, bytes: await f.load() }))),
    });
    w.box = box;
    const go = async () => {
      const all = addresses([to.value, cc.value, bcc.value].join(","));
      const wrong = all.find((p) => !/^[^\s@<>]+@[^\s@<>]+\.[^\s@<>]+$/.test(p.mail));
      if (!all.length || wrong) {
        to.focus();
        return say(wrong ? `Adresse à vérifier : ${wrong.mail}` : "À qui veux-tu l'envoyer ?");
      }
      if (!subject.value.trim() && !(await ask("Envoyer sans objet ?", "Ton mail n'a pas de titre.", [["Revenir", false], ["Envoyer", true, true]]))) return;
      if (/pi[eè]ce jointe|ci-joint|en pj\b/i.test(text.innerText) && !w.files.length && !(await ask("Il manque peut-être un fichier", "Tu parles d'une pièce jointe, mais il n'y en a pas.", [["Revenir", false], ["Envoyer quand même", true, true]]))) return;
      launch(w);
    };
    writing = w;
    document.body.classList.add("writing");
    document.body.append(box);
    list();
    (o.to ? text : to).focus();
  }

  /// Mise en forme gardée, sans les restes d'un collage.
  const body = (e) => `<div style="font-family:sans-serif;font-size:14px">${tidy(e.innerHTML).html}</div>`;

  function hide(w) {
    w.box.remove();
    if (writing === w) writing = null;
    document.body.classList.toggle("writing", !!writing);
  }

  async function drop(w) {
    hide(w);
    if (w.draft) {
      // Vers la corbeille : le brouillon reste récupérable.
      await attempt(async () => {
        const d = await gmail(w.account, "GET", `drafts/${w.draft}?format=minimal`);
        await gmail(w.account, "POST", `messages/${d.message.id}/trash`);
      });
      if (S.folder === "DRAFT") reload();
    }
  }

  /// Ferme l'écriture. Rend `false` si l'utilisateur veut continuer.
  async function leave() {
    const w = writing;
    if (!w) return true;
    if (w.dirty) {
      const v = await ask("Garder ce mail ?", "Il n'est pas encore envoyé.", [["Continuer à écrire", null], ["Jeter", "no"], ["Garder en brouillon", "yes", true]]);
      if (!v) return false;
      if (v === "yes") {
        const ok = await attempt(() => keep(w));
        if (!ok) return false;
      } else if (v === "no") {
        hide(w);
        return true;
      }
    }
    hide(w);
    return true;
  }

  async function keep(w) {
    const m = await w.read();
    // Un brouillon ne change pas de compte : un nouveau est créé ailleurs.
    const id = w.draft && w.account === m.from ? w.draft : "";
    await post(m.from, id ? "PUT" : "POST", id ? `drafts/${id}` : "drafts", mime(m), w.thread && w.account === m.from ? w.thread : "", true);
    say("Brouillon gardé", null, 3000);
    if (S.folder === "DRAFT") reload();
    return true;
  }

  /// Les petits mails partent avec le numéro de leur conversation ; les gros par la voie des fichiers.
  function post(account, method, path, raw, thread, draft) {
    if (raw.length > 4e6) return api(account, "mail", method, `/upload/gmail/v1/users/me/${path}?uploadType=media`, raw, true);
    const m = { raw: btoa(raw).replace(/\+/g, "-").replace(/\//g, "_"), threadId: thread || undefined };
    return gmail(account, method, path, draft ? { message: m } : m);
  }

  async function launch(w) {
    if (pending) await pending.now();
    let m;
    try {
      m = await w.read();
    } catch (e) {
      return oops(e);
    }
    w.box.hidden = true;
    w.box.style.display = "none";
    writing = null;
    document.body.classList.remove("writing");
    let timer;
    const p = {
      now: () => {
        clearTimeout(timer);
        if (pending !== p) return p.work;
        pending = null;
        close();
        p.work = (async () => {
          try {
            const same = w.account === m.from;
            await post(m.from, "POST", "messages/send", mime(m), same ? w.thread : "");
            w.box.remove();
            say("Mail envoyé", null, 3000);
            // L'envoi est fait : l'ancien brouillon n'a plus d'utilité.
            if (w.draft) drop(w);
            changed();
            return true;
          } catch (e) {
            // Rien n'est perdu : la fenêtre d'écriture revient.
            back();
            say(`Mail non envoyé. ${e.text || ""}`, null, 0);
            return false;
          }
        })();
        return p.work;
      },
    };
    const back = () => {
      w.box.hidden = false;
      w.box.style.display = "";
      w.dirty = true;
      writing = w;
      document.body.classList.add("writing");
    };
    pending = p;
    const close = say("Envoi dans 6 secondes…", ["Annuler", () => {
      clearTimeout(timer);
      pending = null;
      back();
    }], 0);
    timer = setTimeout(p.now, 6000);
  }

  async function closing() {
    if (pending && !(await pending.now())) return false;
    return leave();
  }

  function keys(e) {
    const i = S.items.findIndex((t) => S.open && key(t) === key(S.open));
    if (e.key === "Escape" && S.open) shut();
    else if (e.key === "Delete") {
      const all = S.items.filter((t) => S.picked.has(key(t)));
      if (all.length || S.open) remove(all.length ? all : [S.open], "trash");
      S.picked.clear();
    } else if ((e.key === "ArrowDown" || e.key === "ArrowUp") && S.items.length) {
      const t = S.items[i < 0 ? 0 : i + (e.key === "ArrowDown" ? 1 : -1)];
      if (!t || t.draft) return;
      e.preventDefault();
      choose(t);
      $("#rows .on")?.scrollIntoView({ block: "nearest" });
    } else if (e.key === "c" && !e.ctrlKey) {
      e.preventDefault();
      compose({});
    }
  }

  return { start, open, closing, key: keys };
})();

// ---- format des mails ----------------------------------------------------------------------------

const header = (m, name) => (m?.payload?.headers || []).find((x) => x.name.toLowerCase() === name.toLowerCase())?.value?.trim() || "";
const flat = (p) => (p ? [p, ...(p.parts || []).flatMap(flat)] : []);

function partText(p) {
  if (!p.body?.data) return "";
  const set = /charset="?([^";\s]+)/i.exec(header({ payload: p }, "Content-Type"))?.[1];
  const bytes = bytesOf(p.body.data);
  // Gmail convertit presque toujours en UTF-8 ; sinon le mail dit lui-même son codage.
  try {
    return new TextDecoder("utf-8", { fatal: true }).decode(bytes);
  } catch {
    try {
      return new TextDecoder(set || "windows-1252").decode(bytes);
    } catch {
      return new TextDecoder("windows-1252").decode(bytes);
    }
  }
}

const safe = (t) => String(t).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);

/// « "Nom, X" <a@b> , c@d » en personnes.
function addresses(text) {
  const out = [];
  let quoted = false, angle = false, one = "";
  for (const c of `${text || ""},`) {
    if (c === '"') quoted = !quoted;
    if (!quoted && c === "<") angle = true;
    if (!quoted && c === ">") angle = false;
    if ((c === "," || c === ";") && !quoted && !angle) {
      const m = /^(.*)<([^<>]*)>\s*$/.exec(one.trim());
      const mail = (m ? m[2] : one).trim().toLowerCase();
      const name = m ? m[1].trim().replace(/^"|"$/g, "").replace(/\\(.)/g, "$1").trim() : "";
      if (mail) out.push({ name, mail });
      one = "";
    } else one += c;
  }
  return out;
}

/// Retire d'un mail tout ce qui agit : scripts, formulaires, cadres, styles d'Internet.
function tidy(html) {
  const d = new DOMParser().parseFromString(html, "text/html");
  let remote = false;
  d.querySelectorAll("script,noscript,iframe,frame,frameset,object,embed,applet,link,base,meta,title,form>input[type=hidden],svg,math,template,audio,video,portal").forEach((e) => e.remove());
  d.querySelectorAll("form").forEach((e) => e.replaceWith(...e.childNodes));
  for (const e of d.querySelectorAll("*")) {
    for (const { name, value } of [...e.attributes]) {
      if (/^on/i.test(name) || name === "srcset" || name === "ping" || name === "action" || name === "formaction" || name === "target") e.removeAttribute(name);
      if ((name === "background" || name === "style") && /https?:|\/\//i.test(value)) remote = true;
    }
    if (e.localName === "a" || e.localName === "area") {
      const to = e.getAttribute("href") || "";
      if (/^(https?:|mailto:)/i.test(to.trim())) e.title = to;
      else e.removeAttribute("href");
    }
    if (e.localName === "img") {
      const src = (e.getAttribute("src") || "").trim();
      if (/^cid:/i.test(src)) {
        e.setAttribute("data-cid", src.slice(4));
        e.removeAttribute("src");
      } else if (/^(https?:)?\/\//i.test(src)) {
        remote = true;
        e.setAttribute("src", src.replace(/^(http:)?\/\//i, "https://"));
        e.setAttribute("data-far", "");
      } else if (!/^data:image\//i.test(src)) e.removeAttribute("src");
    }
    if (e.localName === "style" && /https?:|\/\//i.test(e.textContent)) remote = true;
  }
  return { html: [...d.head.querySelectorAll("style")].map((s) => s.outerHTML).join("") + d.body.innerHTML, remote };
}

const word = (t) => {
  t = String(t).replace(/[\r\n]+/g, " ");
  if (/^[\x20-\x7e]*$/.test(t)) return t;
  // Un mot codé ne dépasse pas 75 signes, sans couper une lettre.
  const out = [];
  let part = "";
  for (const c of t) {
    if (utf8(part + c).length > 42) {
      out.push(part);
      part = "";
    }
    part += c;
  }
  return [...out, part].map((p) => `=?UTF-8?B?${toBase64(utf8(p))}?=`).join("\r\n ");
};
const wrap = (t) => t.replace(/(.{76})/g, "$1\r\n");
const persons = (t) =>
  addresses(t)
    .map((p) => (p.name ? `${/^[\x20-\x7e]*$/.test(p.name) ? `"${p.name.replace(/["\\\r\n]/g, "")}"` : word(p.name)} <${p.mail.replace(/\s/g, "")}>` : p.mail.replace(/\s/g, "")))
    .join(",\r\n ");

/// Mail complet, au format d'Internet (RFC 5322 et 2045). Que des signes simples.
function mime(m) {
  const mark = () => `lucarne_${[...crypto.getRandomValues(new Uint8Array(12))].map((b) => b.toString(16).padStart(2, "0")).join("")}`;
  const outer = mark(), inner = mark();
  const part = (type, bytes, more = "") => `Content-Type: ${type}\r\nContent-Transfer-Encoding: base64${more}\r\n\r\n${wrap(toBase64(bytes))}\r\n`;
  const ids = (t) => (String(t || "").match(/<[^<>\s]+>/g) || []).join("\r\n ");
  const head = [`From: ${m.from}`, persons(m.to) && `To: ${persons(m.to)}`, persons(m.cc) && `Cc: ${persons(m.cc)}`, persons(m.bcc) && `Bcc: ${persons(m.bcc)}`, `Subject: ${word(m.subject || "")}`, ids(m.answers) && `In-Reply-To: ${ids(m.answers)}`, ids(m.references) && `References: ${ids(m.references)}`, "MIME-Version: 1.0"].filter(Boolean).join("\r\n");
  const both = `Content-Type: multipart/alternative; boundary="${inner}"\r\n\r\n--${inner}\r\n${part("text/plain; charset=UTF-8", utf8(m.text))}--${inner}\r\n${part("text/html; charset=UTF-8", utf8(m.html))}--${inner}--\r\n`;
  if (!m.files.length) return `${head}\r\n${both}`;
  const files = m.files.map((f) => {
    const type = /^[\w.+-]+\/[\w.+-]+$/.test(f.type) ? f.type : "application/octet-stream";
    return `--${outer}\r\n${part(type, f.bytes, `\r\nContent-Disposition: attachment;\r\n filename*=UTF-8''${enc(f.name)}`)}`;
  });
  return `${head}\r\nContent-Type: multipart/mixed; boundary="${outer}"\r\n\r\n--${outer}\r\n${both}${files.join("")}--${outer}--\r\n`;
}
