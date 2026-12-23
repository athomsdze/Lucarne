// Fenêtre Drive : dossiers, fichiers, envois et téléchargements.

const FOLDER = "application/vnd.google-apps.folder";
const PLACES = [
  ["root", "Mon Drive", "home"],
  ["shared", "Partagés avec moi", "people"],
  ["recent", "Récents", "clock"],
  ["starred", "Favoris", "star"],
  ["trash", "Corbeille", "trash"],
];
const FIELDS = "id,name,mimeType,size,modifiedTime,starred,trashed,webViewLink,thumbnailLink,parents,capabilities(canEdit,canTrash,canAddChildren,canDownload)";
const OFFICE = {
  "application/vnd.google-apps.document": ["application/vnd.openxmlformats-officedocument.wordprocessingml.document", ".docx"],
  "application/vnd.google-apps.spreadsheet": ["application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", ".xlsx"],
  "application/vnd.google-apps.presentation": ["application/vnd.openxmlformats-officedocument.presentationml.presentation", ".pptx"],
  "application/vnd.google-apps.drawing": ["image/png", ".png"],
};

const drive = (() => {
  const S = { account: "", place: "root", path: [], q: "", items: [], next: "", chosen: null, round: 0, loading: false, rows: false };

  const sign = (m) =>
    m === FOLDER ? "folder"
    : m.startsWith("image/") ? "image"
    : m.startsWith("video/") ? "film"
    : m.startsWith("audio/") ? "sound"
    : /spreadsheet|excel|csv/.test(m) ? "sheet"
    : /presentation|powerpoint/.test(m) ? "slide"
    : /document|text|word|pdf/.test(m) ? "draft"
    : "file";
  const literal = (t) => `'${t.replace(/\\/g, "\\\\").replace(/'/g, "\\'")}'`;
  const here = () => S.path[S.path.length - 1];

  function start(target) {
    if (!hello.accounts.includes(S.account)) S.account = hello.accounts[0];
    if (hello.accounts.includes(target?.account)) S.account = target.account;
    top();
    go("root");
    open(target);
  }

  function open(target) {
    if (!target) return;
    if (hello.accounts.includes(target.account) && target.account !== S.account) {
      S.account = target.account;
      top();
      go("root");
    }
    if (target.files?.length) send(target.files);
    if (target.item) attempt(async () => {
      const f = await gdrive(S.account, "GET", `files/${enc(target.item)}?` + query({ fields: FIELDS, supportsAllDrives: "true" }));
      if (f.mimeType !== FOLDER) return see(f);
      go("root");
      enter(f);
    });
  }

  function go(place) {
    S.place = place;
    S.q = "";
    S.path = [{ id: place === "root" ? "root" : "", name: PLACES.find((p) => p[0] === place)[1] }];
    side();
    const f = $("#find");
    if (f) f.value = "";
    reload();
  }

  function enter(f) {
    S.q = "";
    $("#find").value = "";
    S.path.push({ id: f.id, name: f.name, add: f.capabilities?.canAddChildren !== false });
    reload();
  }

  function side() {
    const add = h("button", { class: "main", onclick: (e) => menu(e, [["folder", "Nouveau dossier", folder], ["up", "Envoyer des fichiers", () => input.click()]]) }, icon("plus"), h("span", null, "Nouveau"));
    const input = h("input", { type: "file", multiple: true, style: "display:none", onchange: async () => {
      const files = [...input.files];
      if (files.length) await given(files);
      input.value = "";
    } });
    $("#side").replaceChildren(
      h("h1", null, "Drive"), add, input,
      ...PLACES.map(([id, name, i]) => {
        const b = h("button", { class: `nav ${S.place === id ? "on" : ""}`, title: name, onclick: () => go(id) }, icon(i), h("span", null, name));
        if (id === "root") landing(b, () => ({ id: "root", name }));
        if (id === "trash") landing(b, null, (f) => trash(f));
        return b;
      }),
      h("div", { id: "space" })
    );
    space();
  }

  async function space() {
    const r = await gdrive(S.account, "GET", "about?fields=storageQuota(limit,usage)").catch(() => null);
    const box = $("#space");
    if (!r || !box) return;
    const used = Number(r.storageQuota?.usage || 0), limit = Number(r.storageQuota?.limit || 0);
    box.replaceChildren(limit ? `${weight(used)} sur ${weight(limit)}` : `${weight(used)} utilisés`, limit ? h("div", { class: "bar" }, h("i", { style: `width:${Math.min(100, (used / limit) * 100)}%` })) : "");
  }

  function top() {
    $("#top").replaceChildren(
      search("Rechercher dans Drive", S.q, (q) => {
        if (q === S.q) return;
        S.q = q;
        reload();
      }),
      h("div", { class: "grow" }),
      pickAccount(false, S.account, (a) => {
        S.account = a;
        go("root");
      }),
      tool(S.rows ? "grid" : "all", S.rows ? "Voir en grille" : "Voir en liste", () => {
        S.rows = !S.rows;
        top();
        draw();
      }),
      tool("reload", "Actualiser", () => reload())
    );
  }

  function filter() {
    if (S.q) return `trashed=false and name contains ${literal(S.q)}`;
    if (S.path.length > 1 || S.place === "root") return `${literal(here().id)} in parents and trashed=${S.place === "trash"}`;
    return { shared: "sharedWithMe=true and trashed=false", recent: `trashed=false and mimeType!='${FOLDER}'`, starred: "starred=true and trashed=false", trash: "trashed=true" }[S.place];
  }

  async function reload() {
    S.round++;
    S.items = [];
    S.next = "";
    S.chosen = null;
    S.loading = false;
    draw();
    await more(true);
  }

  async function more(first) {
    if (S.loading || (!first && !S.next)) return;
    S.loading = true;
    draw();
    const round = S.round;
    const recent = S.place === "recent" && !S.q && S.path.length === 1;
    try {
      const r = await gdrive(S.account, "GET", "files?" + query({ q: filter(), pageSize: 60, pageToken: S.next, orderBy: recent ? "recency desc" : "folder,name_natural", fields: `nextPageToken,files(${FIELDS})`, supportsAllDrives: "true", includeItemsFromAllDrives: "true" }));
      if (round !== S.round) return;
      S.items.push(...(r.files || []));
      S.next = r.nextPageToken || "";
    } catch (e) {
      if (round !== S.round) return;
      S.next = "";
      oops(e);
    }
    S.loading = false;
    draw();
  }

  // ---- affichage -----------------------------------------------------------------------------

  function draw() {
    const old = $(".drive");
    const at = old?.scrollTop || 0;
    const box = h("div", { class: "drive scroll", oncontextmenu: (e) => e.target.closest("[data-file]") || (e.preventDefault(), addable() && menu(e, [["folder", "Nouveau dossier", folder]])) });
    endless(box, () => more());
    const path = h("div", { class: "path" });
    S.path.forEach((p, i) => {
      if (i) path.append(h("span", { class: "dim" }, "›"));
      const b = h("button", { class: "cut", onclick: () => (S.path.splice(i + 1), (S.q = ""), reload()) }, p.name);
      if (p.id && S.place !== "trash") landing(b, () => p);
      path.append(b);
    });
    if (S.q) path.append(h("span", { class: "dim" }, `›  Recherche : ${S.q}`));
    box.append(path);
    const folders = S.items.filter((f) => f.mimeType === FOLDER), files = S.items.filter((f) => f.mimeType !== FOLDER);
    if (S.rows) box.append(...S.items.map(rowOf));
    else {
      if (folders.length) box.append(h("div", { class: "part" }, "Dossiers"), h("div", { class: "tiles" }, folders.map((f) => tile(f))));
      if (files.length) box.append(h("div", { class: "part" }, "Fichiers"), h("div", { class: "tiles" }, files.map((f) => tile(f, true))));
    }
    if (S.loading) box.append(h("div", { class: "wait" }));
    else if (!S.items.length) box.append(h("div", { class: "empty" }, S.q ? "Aucun fichier trouvé." : S.place === "root" ? "Ce dossier est vide. Glisse des fichiers ici pour les envoyer." : "Rien ici."));
    $("#view").replaceChildren(box);
    box.scrollTop = at;
  }

  const common = (f, cls) => ({
    class: `${cls} ${S.chosen === f.id ? "on" : ""}`,
    tabindex: "0",
    title: f.name,
    "data-file": f.id,
    draggable: S.place === "trash" ? null : "true",
    onclick: (e) => pick(f, e.currentTarget),
    ondblclick: () => act(f),
    onkeydown: (e) => {
      if (e.target !== e.currentTarget) return;
      if (e.key === "Enter") act(f);
      if (e.key === "Delete") trash(f);
      if (e.key === "F2") rename(f);
    },
    oncontextmenu: (e) => (e.preventDefault(), pick(f, e.currentTarget), menu(e, entries(f))),
    ondragstart: (e) => {
      moving = f;
      e.dataTransfer.effectAllowed = "move";
      e.dataTransfer.setData("text/plain", f.name);
    },
    ondragend: () => (moving = null),
  });

  function pick(f, e) {
    S.chosen = f.id;
    document.querySelectorAll("[data-file].on").forEach((x) => x.classList.remove("on"));
    e.classList.add("on");
  }

  const dots = (f) => tool("more", "Actions", stop((e) => menu(e, entries(f))));
  const flag = (f) => (f.starred ? h("span", { class: "flag" }, icon("star")) : null);

  function tile(f, pic) {
    const e = h("div", common(f, "tile"));
    if (pic) {
      const box = h("div", { class: "pic" }, icon(sign(f.mimeType)));
      if (f.thumbnailLink?.startsWith("https://")) {
        const img = h("img", { src: f.thumbnailLink, alt: "", loading: "lazy", draggable: false, referrerpolicy: "no-referrer" });
        img.onload = () => box.replaceChildren(img);
        img.loading = "eager";
      }
      e.append(box);
    }
    e.append(h("div", { class: "cap" }, icon(sign(f.mimeType)), h("span", { class: "cut grow" }, f.name), flag(f), dots(f)));
    if (f.mimeType === FOLDER && S.place !== "trash") landing(e, () => f);
    return e;
  }

  function rowOf(f) {
    const e = h("div", common(f, "line-file"), icon(sign(f.mimeType)), h("span", { class: "cut" }, f.name, "  ", flag(f)), h("span", { class: "dim" }, day(Date.parse(f.modifiedTime))), h("span", { class: "dim" }, weight(f.size)), dots(f));
    if (f.mimeType === FOLDER && S.place !== "trash") landing(e, () => f);
    return e;
  }

  const entries = (f) =>
    S.place === "trash"
      ? [["inbox", "Restaurer", () => restore(f)]]
      : [
          ["open", f.mimeType === FOLDER ? "Ouvrir" : "Voir", () => act(f)],
          f.webViewLink && ["open", "Ouvrir dans Google", () => web(f)],
          f.mimeType !== FOLDER && ["down", "Télécharger", () => fetchFile(f)],
          "-",
          ["star", f.starred ? "Retirer des favoris" : "Mettre en favori", () => star(f)],
          f.webViewLink && ["link", "Copier le lien", () => copyText(f.webViewLink)],
          f.capabilities?.canEdit && ["write", "Renommer", () => rename(f)],
          f.capabilities?.canEdit && ["move", "Déplacer…", () => move(f)],
          f.capabilities?.canTrash && "-",
          f.capabilities?.canTrash && ["trash", "Mettre à la corbeille", () => trash(f)],
        ];

  // ---- actions -------------------------------------------------------------------------------

  const act = (f) => (S.place === "trash" ? menuless(f) : f.mimeType === FOLDER ? enter(f) : see(f));
  const menuless = () => say("Restaure-le d'abord pour l'ouvrir.");
  const web = (f) => tell({ op: "browse", url: f.webViewLink });
  const patch = (f, body, more = {}) => gdrive(S.account, "PATCH", `files/${enc(f.id)}?` + query({ fields: FIELDS, supportsAllDrives: "true", ...more }), body);

  function see(f) {
    const pdf = f.mimeType in OFFICE;
    const mime = pdf ? "application/pdf" : f.mimeType;
    const extra = [f.webViewLink ? h("button", { class: "edge", onclick: () => web(f) }, "Ouvrir dans Google") : null, h("button", { class: "edge", onclick: () => fetchFile(f) }, "Télécharger")];
    const load = async () => {
      if (!pdf && !viewable(mime)) throw { text: "Pas d'aperçu pour ce genre de fichier." };
      if (Number(f.size) > 30e6) throw { text: "Fichier trop gros pour un aperçu. Télécharge-le." };
      const path = `/drive/v3/files/${enc(f.id)}` + (pdf ? `/export?mimeType=${enc(mime)}` : "?alt=media&supportsAllDrives=true");
      const r = await call("data", { account: S.account, path });
      if (r.status !== 200) throw new Trouble(r.status, S.account);
      return bytesOf(r.body);
    };
    preview(f.name, mime, load, extra);
  }

  function fetchFile(f) {
    if (f.mimeType === FOLDER) return say("Un dossier entier se télécharge depuis Google.", ["Ouvrir", () => web(f)]);
    const office = OFFICE[f.mimeType];
    if (!office && f.mimeType.startsWith("application/vnd.google-apps")) return web(f);
    const path = `/drive/v3/files/${enc(f.id)}` + (office ? `/export?mimeType=${enc(office[0])}` : "?alt=media&supportsAllDrives=true");
    download(S.account, path, office && !f.name.endsWith(office[1]) ? f.name + office[1] : f.name);
  }

  async function star(f) {
    f.starred = !f.starred;
    draw();
    await attempt(() => patch(f, { starred: f.starred }), () => ((f.starred = !f.starred), draw()));
  }

  async function rename(f) {
    const name = await askName("Renommer", f.name, "Renommer");
    if (!name || name === f.name) return;
    const old = f.name;
    f.name = name;
    draw();
    await attempt(() => patch(f, { name }), () => ((f.name = old), draw()));
    changed();
  }

  async function trash(f) {
    const account = S.account;
    S.items = S.items.filter((x) => x !== f);
    draw();
    const back = () => account === S.account && reload();
    const put = (trashed) => gdrive(account, "PATCH", `files/${enc(f.id)}?supportsAllDrives=true`, { trashed });
    if (await attempt(() => put(true), back)) {
      say(`« ${f.name} » est à la corbeille`, ["Annuler", () => attempt(() => put(false)).then(() => (back(), changed()))], 8000);
      changed();
    }
  }

  async function restore(f) {
    S.items = S.items.filter((x) => x !== f);
    draw();
    if (await attempt(() => patch(f, { trashed: false }), reload)) say("Restauré");
  }

  async function folder() {
    const parent = addable() ? here().id : "root";
    const name = await askName("Nouveau dossier", "Nouveau dossier", "Créer");
    if (name && (await attempt(() => create(name, parent)))) reload();
  }
  const create = (name, parent) => gdrive(S.account, "POST", `files?fields=${FIELDS}&supportsAllDrives=true`, { name, mimeType: FOLDER, parents: [parent] });
  /// Un dossier où l'on peut ajouter est affiché.
  const addable = () => !S.q && S.place !== "trash" && !!here().id && here().add !== false;

  async function move(f, to) {
    to ??= await choose("Déplacer vers", `« ${f.name} »`, "Déplacer ici", null, f.id);
    if (!to || to.id === f.id || f.parents?.includes(to.id)) return;
    const from = (f.parents || []).join(",");
    const account = S.account;
    S.items = S.items.filter((x) => x !== f);
    draw();
    const done = await attempt(() => patch(f, {}, { addParents: to.id, removeParents: from }), reload);
    if (!done) return;
    // « root » n'est qu'un surnom : Google donne le vrai numéro du dossier.
    const now = (done.parents || [to.id]).join(",");
    say(`Déplacé dans « ${to.name} »`, from ? ["Annuler", () => attempt(() => gdrive(account, "PATCH", `files/${enc(f.id)}?` + query({ addParents: from, removeParents: now, supportsAllDrives: "true" }), {})).then(reload)] : null, 8000);
    if (S.q || S.place !== "root") reload();
  }

  // ---- choix d'un dossier --------------------------------------------------------------------

  /// Demande où aller. `first` : dossier proposé d'abord ; `not` : dossier à ne pas proposer.
  function choose(title, text, button, first, not) {
    return dialog("", (box, close) => {
      let path = [{ id: "root", name: "Mon Drive" }];
      if (first && first.id !== "root") path = first.path || [...path, first];
      const crumbs = h("div", { class: "row", style: "flex-wrap:wrap;gap:2px" });
      const list = h("div", { class: "list" });
      const last = h("div", { class: "row", style: "flex-wrap:wrap" });
      const done = h("button", { class: "main", autofocus: true, onclick: () => close(path[path.length - 1]) });
      const line = (f, f2) => h("button", { class: "nav", onclick: f2 }, icon("folder"), h("span", { class: "cut" }, f.name));
      let round = 0;
      const show = async () => {
        const mine = ++round;
        crumbs.replaceChildren(...path.flatMap((p, i) => [i ? h("span", { class: "dim" }, "›") : "", h("button", { style: "padding:3px 6px", onclick: () => ((path = path.slice(0, i + 1)), show()) }, p.name)]));
        done.textContent = button;
        list.replaceChildren(h("div", { class: "wait" }));
        const r = await attempt(() => gdrive(S.account, "GET", "files?" + query({ q: `${literal(path[path.length - 1].id)} in parents and mimeType='${FOLDER}' and trashed=false`, pageSize: 200, orderBy: "name_natural", fields: "files(id,name)" })));
        if (mine !== round) return;
        const all = (r?.files || []).filter((f) => f.id !== not);
        list.replaceChildren(...(all.length ? all.map((f) => line(f, () => (path.push(f), show()))) : [h("div", { class: "dim", style: "padding:14px" }, "Pas de dossier ici.")]));
      };
      const make = async () => {
        const name = await askName("Nouveau dossier", "Nouveau dossier", "Créer");
        const f = name && (await attempt(() => create(name, path[path.length - 1].id)));
        if (f) {
          path.push(f);
          show();
        }
      };
      box.append(h("h3", null, title), h("div", { class: "dim cut" }, text), last, crumbs, list,
        h("div", { class: "end" }, h("button", { class: "edge", style: "margin-right:auto", onclick: make }, "Nouveau dossier"), h("button", { class: "edge", onclick: () => close() }, "Annuler"), done));
      show();
      gdrive(S.account, "GET", "files?" + query({ q: `mimeType='${FOLDER}' and trashed=false and 'me' in owners`, pageSize: 5, orderBy: "recency desc", fields: "files(id,name)" })).then(
        (r) => {
          const all = (r.files || []).filter((f) => f.id !== not).slice(0, 4);
          if (all.length) last.replaceChildren(h("span", { class: "dim" }, "Derniers dossiers :"), ...all.map((f) => h("button", { class: "edge cut", style: "max-width:180px;padding:4px 10px", onclick: () => ((path = [{ id: "root", name: "Mon Drive" }, f]), show()) }, f.name)));
        },
        () => {}
      );
    });
  }

  // ---- glisser-déposer -----------------------------------------------------------------------

  let moving = null;
  const outside = (e) => [...(e.dataTransfer?.types || [])].includes("Files") && !moving;

  /// Endroit où lâcher un fichier du Drive ou du PC. `other` remplace le déplacement.
  function landing(e, to, other) {
    let depth = 0;
    const over = (on) => e.classList.toggle("over", on);
    e.addEventListener("dragenter", (ev) => {
      if (!moving && !(outside(ev) && to)) return;
      depth++;
      over(true);
    });
    e.addEventListener("dragleave", () => (depth = Math.max(0, depth - 1)) || over(false));
    e.addEventListener("dragover", (ev) => {
      if (moving || (outside(ev) && to)) ev.preventDefault();
    });
    e.addEventListener("drop", (ev) => {
      ev.preventDefault();
      depth = 0;
      over(false);
      if (moving) {
        ev.stopPropagation();
        const f = moving;
        moving = null;
        if (other) other(f);
        else move(f, to());
      } else if (to && outside(ev)) {
        ev.stopPropagation();
        $("#drop").classList.remove("on");
        given([...ev.dataTransfer.files], to());
      }
    });
  }

  let depth = 0;
  addEventListener("dragenter", (e) => page === drive && outside(e) && !$(".veil") && (depth++, $("#drop").classList.add("on")));
  addEventListener("dragleave", (e) => outside(e) && (depth = Math.max(0, depth - 1)) === 0 && $("#drop").classList.remove("on"));
  addEventListener("dragover", (e) => outside(e) && e.preventDefault());
  addEventListener("drop", (e) => {
    depth = 0;
    $("#drop").classList.remove("on");
    if (e.target.closest?.("#write")) return;
    e.preventDefault();
    if (page === drive && outside(e) && !$(".veil")) given([...e.dataTransfer.files]);
  });

  /// Le programme retrouve les vrais fichiers, puis on demande où les mettre.
  async function given(files, to) {
    if (!files.length) return;
    const r = await call("dropped", {}, files);
    const all = r.status === 200 ? JSON.parse(r.body) : [];
    if (!all.length) return say("Ces fichiers ne peuvent pas être envoyés.");
    send(all, to);
  }

  async function send(all, to) {
    const account = S.account;
    const size = all.reduce((n, f) => n + f.size, 0);
    const what = all.length === 1 ? `« ${all[0].name} »` : `${all.length} éléments`;
    const first = to ? { id: to.id, name: to.name } : addable() ? { ...here(), path: S.place === "root" ? S.path.map((p) => ({ ...p })) : null } : null;
    const place = await choose("Où les mettre ?", `${what}, ${weight(size)}${hello.accounts.length > 1 ? `, sur ${account}` : ""}`, "Envoyer ici", first);
    if (!place) return;
    const job = call("upload", { account, parent: place.id, files: all.map((f) => f.path) });
    const r = await follow(`Envoi de ${what}`, job);
    if (r.status === 200) say(`Envoyé dans « ${place.name} »`, null, 6000);
    else oops(new Trouble(r.status, account));
    changed();
    if (account === S.account) {
      reload();
      space();
    }
  }

  const running = () => progressing.size > 0;
  async function closing() {
    if (!running()) return true;
    return !!(await ask("Un transfert est en cours", "Fermer la fenêtre l'arrêtera.", [["Attendre", false, true], ["Fermer", true]]));
  }

  function keys(e) {
    if (e.key === "Backspace" && S.path.length > 1) {
      S.path.pop();
      reload();
    }
  }

  return { start, open, closing, key: keys };
})();
