import "./styles.css";
import {
  api,
  esAndroid,
  guardarLicencia,
  copiarTexto,
  elegirArchivoLicencia,
  escanearQr,
  confirmarAccion,
} from "./api.js";

// ---------------------------------------------------------------------------
// Iconos SVG (inline, sin dependencias)
// ---------------------------------------------------------------------------
const svg = (paths, size = 20) =>
  `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${paths}</svg>`;

const ICON = {
  key: (s = 20) =>
    svg(
      '<path d="M21 2l-2 2m-7.61 7.61a5.5 5.5 0 1 1-7.778 7.778 5.5 5.5 0 0 1 7.777-7.777zm0 0L15.5 7.5m0 0l3 3L22 7l-3-3m-3.5 3.5L19 4"/>',
      s
    ),
  plus: (s = 21) => svg('<path d="M12 5v14M5 12h14"/>', s),
  history: (s = 21) =>
    svg(
      '<path d="M3 12a9 9 0 1 0 3-6.7L3 8"/><path d="M3 3v5h5"/><path d="M12 7v5l3 2"/>',
      s
    ),
  shield: (s = 21) =>
    svg(
      '<path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/><path d="m9 12 2 2 4-4"/>',
      s
    ),
  sliders: (s = 21) =>
    svg(
      '<path d="M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M1 14h6M9 8h6M17 16h6"/>',
      s
    ),
  lock: (s = 18) =>
    svg(
      '<rect x="3" y="11" width="18" height="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/>',
      s
    ),
  check: (s = 18) => svg('<path d="m5 12 5 5L20 7"/>', s),
  copy: (s = 16) =>
    svg(
      '<rect x="9" y="9" width="13" height="13" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/>',
      s
    ),
  download: (s = 16) =>
    svg('<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M7 10l5 5 5-5M12 15V3"/>', s),
  trash: (s = 16) =>
    svg(
      '<path d="M3 6h18M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6M10 11v6M14 11v6"/>',
      s
    ),
  file: (s = 16) =>
    svg(
      '<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><path d="M14 2v6h6"/>',
      s
    ),
  qr: (s = 18) =>
    svg(
      '<rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/><path d="M14 14h3v3h-3zM20 14v3M14 20h6"/>',
      s
    ),
  warn: (s = 16) =>
    svg(
      '<path d="M10.29 3.86 1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0z"/><path d="M12 9v4M12 17h.01"/>',
      s
    ),
};

// ---------------------------------------------------------------------------
// Estado
// ---------------------------------------------------------------------------
const state = {
  tab: "nueva",
  key: { configurada: false, desbloqueada: false, publicKeyB64: null, coincideVentabox: false },
  result: null,
  history: [],
  validation: null,
};

const DIAS_PRESETS = [30, 90, 180, 365];
const DIAS_DEFAULT = 365;
const DIAS_MIN = 1;
const DIAS_MAX = 3650;

// ---------------------------------------------------------------------------
// Utilidades
// ---------------------------------------------------------------------------
function esc(valor) {
  return String(valor ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

function errMsg(err) {
  if (typeof err === "string") return err;
  if (err && typeof err.message === "string") return err.message;
  return String(err);
}

const $ = (sel, root = document) => root.querySelector(sel);
const $$ = (sel, root = document) => Array.from(root.querySelectorAll(sel));
const bind = (id, evento, fn) => {
  const el = document.getElementById(id);
  if (el) el.addEventListener(evento, fn);
  return el;
};

function hoyLocalYmd() {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(
    d.getDate()
  ).padStart(2, "0")}`;
}

function sumarDiasYmd(ymd, dias) {
  const [y, m, d] = ymd.split("-").map(Number);
  // Mediodía local: evita saltos por horario de verano.
  const f = new Date(y, m - 1, d + dias, 12);
  return `${f.getFullYear()}-${String(f.getMonth() + 1).padStart(2, "0")}-${String(
    f.getDate()
  ).padStart(2, "0")}`;
}

function diasEntreYmd(desde, hasta) {
  const [y1, m1, d1] = desde.split("-").map(Number);
  const [y2, m2, d2] = hasta.split("-").map(Number);
  return Math.round((Date.UTC(y2, m2 - 1, d2) - Date.UTC(y1, m1 - 1, d1)) / 86400000);
}

function abreviarFingerprint(fp) {
  if (!fp) return "";
  if (fp.length <= 22) return fp;
  return `${fp.slice(0, 10)}…${fp.slice(-8)}`;
}

function slugCliente(cliente) {
  const slug = String(cliente || "")
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 32)
    .replace(/-+$/g, "");
  return slug || "cliente";
}

let toastTimer = null;
function toast(mensaje, tipo = "ok") {
  const el = $("#toast");
  if (!el) return;
  el.textContent = mensaje;
  el.classList.toggle("error", tipo === "error");
  el.classList.add("show");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.remove("show"), 3200);
}

function setBtnBusy(btn, busy, busyText, normalText) {
  if (!btn) return;
  btn.disabled = busy;
  btn.textContent = busy ? busyText : normalText;
}

function mostrarError(id, mensaje) {
  const el = document.getElementById(id);
  if (!el) return;
  if (mensaje) {
    el.textContent = mensaje;
    el.hidden = false;
  } else {
    el.hidden = true;
    el.textContent = "";
  }
}

async function guardarConToast(json, nombre) {
  const res = await guardarLicencia(json, nombre);
  if (res.ok) toast("Licencia guardada");
  else if (!res.cancelado) toast(`No se pudo guardar: ${res.error}`, "error");
}

async function copiarConToast(texto) {
  try {
    await copiarTexto(texto);
    toast("Copiado al portapapeles");
  } catch (err) {
    toast(`No se pudo copiar: ${errMsg(err)}`, "error");
  }
}

// ---------------------------------------------------------------------------
// Shell de la app
// ---------------------------------------------------------------------------
const NAV_ITEMS = [
  { id: "nueva", label: "Nueva", icon: ICON.plus },
  { id: "historial", label: "Historial", icon: ICON.history },
  { id: "validar", label: "Validar", icon: ICON.shield },
  { id: "ajustes", label: "Ajustes", icon: ICON.sliders },
];

function montarShell() {
  const app = $("#app");
  app.innerHTML = `
    <div class="shell">
      <header class="topbar">
        <div class="brand">
          <div class="brand-icon">${ICON.key(21)}</div>
          <div>
            <h1>VentaBox <span>Licencias</span></h1>
            <p class="brand-sub">Emisión de licencias firmadas</p>
          </div>
        </div>
        <div id="keyStatus"></div>
      </header>
      <main id="view" class="view"></main>
      <nav class="bottomnav" aria-label="Secciones">
        ${NAV_ITEMS.map(
          (n) => `
          <button type="button" class="nav-btn" data-tab="${n.id}">
            ${n.icon()}
            <span>${n.label}</span>
          </button>`
        ).join("")}
      </nav>
      <div id="toast" class="toast" role="status" aria-live="polite"></div>
    </div>`;

  $$(".nav-btn", app).forEach((btn) => {
    btn.addEventListener("click", () => irATab(btn.dataset.tab));
  });
}

function actualizarHeader() {
  const k = state.key;
  const el = $("#keyStatus");
  if (!el) return;
  if (!k.configurada) {
    el.innerHTML = '<span class="pill pill-neutral">Sin clave</span>';
  } else if (k.desbloqueada) {
    el.innerHTML = `<span class="pill pill-ok">${ICON.check(13)} Desbloqueada</span>`;
  } else {
    el.innerHTML = `<span class="pill pill-warn">${ICON.lock(12)} Bloqueada</span>`;
  }
}

function irATab(tab) {
  state.tab = tab;
  renderView();
}

function renderView() {
  $$(".nav-btn").forEach((b) => b.classList.toggle("active", b.dataset.tab === state.tab));
  actualizarHeader();
  switch (state.tab) {
    case "nueva":
      renderNueva();
      break;
    case "historial":
      renderHistorial();
      break;
    case "validar":
      renderValidar();
      break;
    case "ajustes":
      renderAjustes();
      break;
  }
}

async function refrescarClave() {
  try {
    state.key = await api.estadoClave();
  } catch (err) {
    toast(errMsg(err), "error");
  }
  actualizarHeader();
}

// ---------------------------------------------------------------------------
// Pestaña: Nueva licencia
// ---------------------------------------------------------------------------
function renderNueva() {
  const view = $("#view");
  const k = state.key;

  if (!k.configurada) {
    view.innerHTML = `
      <section class="card notice-card">
        <div class="notice-icon">${ICON.key(28)}</div>
        <h2>Configurá tu clave privada</h2>
        <p>Para firmar licencias importá una sola vez el contenido de <code>private_key.txt</code>. Se guarda cifrado con tu PIN en este dispositivo.</p>
        <button type="button" class="btn btn-primary btn-block" id="goAjustes">Ir a Ajustes</button>
      </section>`;
    bind("goAjustes", "click", () => irATab("ajustes"));
    return;
  }

  if (!k.desbloqueada) {
    view.innerHTML = `
      <section class="card notice-card">
        <div class="notice-icon">${ICON.lock(26)}</div>
        <h2>Clave bloqueada</h2>
        <p>Ingresá tu PIN para desbloquear la clave privada y poder emitir licencias.</p>
        <form id="unlockForm" class="form" novalidate>
          <label class="field">
            <span>PIN</span>
            <input id="unlockPin" type="password" autocomplete="off" placeholder="Tu PIN" />
          </label>
          <p class="form-error" id="unlockError" hidden></p>
          <button type="submit" class="btn btn-primary btn-block">Desbloquear</button>
        </form>
      </section>`;
    const form = $("#unlockForm");
    form.addEventListener("submit", async (e) => {
      e.preventDefault();
      mostrarError("unlockError", null);
      const btn = form.querySelector('button[type="submit"]');
      setBtnBusy(btn, true, "Desbloqueando…", "Desbloquear");
      try {
        state.key = await api.desbloquear($("#unlockPin").value);
        toast("Clave desbloqueada");
        renderView();
      } catch (err) {
        mostrarError("unlockError", errMsg(err));
        setBtnBusy(btn, false, "", "Desbloquear");
      }
    });
    return;
  }

  view.innerHTML = `
    <section class="card">
      <h2 class="section-title">Nueva licencia</h2>
      <form id="licForm" class="form" novalidate>
        <label class="field">
          <span>Cliente</span>
          <input id="cliente" type="text" maxlength="120" placeholder="Nombre del cliente o negocio" autocomplete="off" />
        </label>
        <label class="field">
          <span>Fingerprint del equipo</span>
          <textarea id="fingerprint" rows="2" maxlength="256" placeholder="Pegá el código que muestra VentaBox en Configuración → Licencia" spellcheck="false" autocapitalize="off" autocomplete="off"></textarea>
        </label>
        ${
          esAndroid
            ? `<button type="button" class="btn btn-secondary btn-block" id="scanBtn">${ICON.qr(18)} Escanear QR de VentaBox</button>`
            : ""
        }
        <div class="field">
          <span>Duración</span>
          <div class="chips" id="diasChips">
            ${DIAS_PRESETS.map(
              (d) =>
                `<button type="button" class="chip-btn${
                  d === DIAS_DEFAULT ? " active" : ""
                }" data-dias="${d}">${d} días</button>`
            ).join("")}
          </div>
          <label class="field field-sublabel">
            <span>Días personalizados</span>
            <input id="diasCustom" type="number" min="${DIAS_MIN}" max="${DIAS_MAX}" step="1" inputmode="numeric" placeholder="1 – ${DIAS_MAX}" />
          </label>
          <p class="expiry-preview" id="expiryPreview"></p>
        </div>
        <div class="field">
          <span>Plan</span>
          <div class="chips" id="planChips">
            <button type="button" class="chip-btn active" data-plan="basico">Plan Básico</button>
            <button type="button" class="chip-btn" data-plan="pro">Plan Pro</button>
          </div>
          <p class="muted small" id="planHint">Básico: 1 negocio extra y 1 almacén extra. Cajas y móviles según «Cajas extra»: PC + 1 móvil con 0 extra; cada extra suma 1 móvil, tanto en Básico como en Pro.</p>
        </div>
        <div class="field">
          <label class="field field-sublabel">
            <span>Cajas extra</span>
            <input id="cajasExtra" type="number" min="0" step="1" inputmode="numeric" value="0" />
          </label>
          <p class="muted small">Cada caja extra habilita 1 teléfono/tablet adicional. Básico incluye PC + 1 móvil; Pro también usa este cupo.</p>
        </div>
        <p class="form-error" id="licError" hidden></p>
        <button type="submit" class="btn btn-primary btn-block btn-lg" id="genBtn">Generar licencia</button>
      </form>
    </section>
    <div id="resultado"></div>`;

  const chips = $$(".chip-btn", $("#diasChips"));
  const custom = $("#diasCustom");
  const preview = $("#expiryPreview");
  const planChips = $$(".chip-btn", $("#planChips"));

  function planSeleccionado() {
    const activo = planChips.find((c) => c.classList.contains("active"));
    return activo ? activo.dataset.plan : "basico";
  }

  function diasSeleccionados() {
    const txt = custom.value.trim();
    if (txt !== "") return Number(txt);
    const activo = chips.find((c) => c.classList.contains("active"));
    return activo ? Number(activo.dataset.dias) : DIAS_DEFAULT;
  }

  function actualizarPreview() {
    const dias = diasSeleccionados();
    if (!Number.isInteger(dias) || dias < DIAS_MIN || dias > DIAS_MAX) {
      preview.textContent = `Ingresá una cantidad de días entre ${DIAS_MIN} y ${DIAS_MAX}.`;
      preview.classList.add("invalid");
      return;
    }
    preview.classList.remove("invalid");
    const hoy = hoyLocalYmd();
    const expira = sumarDiasYmd(hoy, dias);
    preview.textContent = `Emitida hoy ${hoy} · vence el ${expira} (${dias} ${
      dias === 1 ? "día" : "días"
    })`;
  }

  chips.forEach((chip) => {
    chip.addEventListener("click", () => {
      chips.forEach((c) => c.classList.remove("active"));
      chip.classList.add("active");
      custom.value = "";
      actualizarPreview();
    });
  });
  custom.addEventListener("input", () => {
    if (custom.value.trim() !== "") chips.forEach((c) => c.classList.remove("active"));
    actualizarPreview();
  });
  planChips.forEach((chip) => {
    chip.addEventListener("click", () => {
      planChips.forEach((c) => c.classList.remove("active"));
      chip.classList.add("active");
    });
  });
  actualizarPreview();

  const scanBtn = $("#scanBtn");
  if (scanBtn) {
    scanBtn.addEventListener("click", async () => {
      setBtnBusy(scanBtn, true, "Abriendo cámara…", `${ICON.qr(18)} Escanear QR de VentaBox`);
      try {
        const contenido = await escanearQr();
        if (contenido) {
          $("#fingerprint").value = contenido.trim();
          toast("QR escaneado");
        }
      } catch (err) {
        toast(`No se pudo escanear: ${errMsg(err)}`, "error");
      } finally {
        scanBtn.disabled = false;
        scanBtn.innerHTML = `${ICON.qr(18)} Escanear QR de VentaBox`;
      }
    });
  }

  const form = $("#licForm");
  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    mostrarError("licError", null);
    const cliente = $("#cliente").value.trim();
    const fingerprint = $("#fingerprint").value.trim();
    const dias = diasSeleccionados();

    if (!cliente) return mostrarError("licError", "Ingresá el nombre del cliente.");
    if (!fingerprint) return mostrarError("licError", "Ingresá o escaneá el fingerprint del equipo.");
    if (!Number.isInteger(dias) || dias < DIAS_MIN || dias > DIAS_MAX) {
      return mostrarError(
        "licError",
        `La duración debe ser un número entero de días entre ${DIAS_MIN} y ${DIAS_MAX}.`
      );
    }

    const cajasTxt = $("#cajasExtra").value.trim();
    const cajasExtra = cajasTxt === "" ? 0 : Number(cajasTxt);
    if (!Number.isInteger(cajasExtra) || cajasExtra < 0 || cajasExtra > 4294967295) {
      return mostrarError(
        "licError",
        "Las cajas extra deben ser un número entero entre 0 y 4294967295."
      );
    }

    const btn = $("#genBtn");
    setBtnBusy(btn, true, "Generando…", "Generar licencia");
    try {
      state.result = await api.crearLicencia(cliente, fingerprint, dias, planSeleccionado(), cajasExtra);
      try {
        state.history = await api.listarHistorial();
      } catch {
        /* el historial se recarga al abrir la pestaña */
      }
      renderResultado();
      $("#resultado")?.scrollIntoView({ behavior: "smooth", block: "nearest" });
      toast("Licencia generada");
    } catch (err) {
      mostrarError("licError", errMsg(err));
      if (errMsg(err).includes("bloqueada")) {
        await refrescarClave();
        renderView();
      }
    } finally {
      const b = $("#genBtn");
      if (b) setBtnBusy(b, false, "", "Generar licencia");
    }
  });

  renderResultado();
}

function renderResultado() {
  const cont = $("#resultado");
  if (!cont) return;
  if (!state.result) {
    cont.innerHTML = "";
    return;
  }
  const r = state.result;
  const d = r.data;
  const esPro = (d.features || []).includes("pro");
  const cajasTexto = d.cajas_extra == null ? "Sin límite (legacy)" : String(d.cajas_extra);
  cont.innerHTML = `
    <section class="card card-success">
      <div class="success-head">
        <div class="success-icon">${ICON.check(22)}</div>
        <div>
          <h2>Licencia generada</h2>
          <p class="muted small">Firmada con Ed25519 y guardada en el historial.</p>
        </div>
      </div>
      <dl class="summary">
        <div><dt>Cliente</dt><dd>${esc(d.cliente)}</dd></div>
        <div><dt>Fingerprint</dt><dd class="mono">${esc(d.fingerprint)}</dd></div>
        <div><dt>Plan</dt><dd>${esPro ? "Pro" : "Básico"}</dd></div>
        <div><dt>Cajas extra</dt><dd>${cajasTexto}</dd></div>
        <div><dt>Emitida</dt><dd>${esc(d.emitida)}</dd></div>
        <div><dt>Expira</dt><dd>${esc(d.expira)}</dd></div>
      </dl>
      <div class="btn-row">
        <button type="button" class="btn btn-primary" id="saveRes">${ICON.download(16)} Guardar .lic</button>
        <button type="button" class="btn btn-secondary" id="copyRes">${ICON.copy(16)} Copiar JSON</button>
      </div>
      <button type="button" class="btn btn-ghost btn-block" id="newRes">Generar otra licencia</button>
    </section>`;

  bind("saveRes", "click", () => guardarConToast(r.json, r.nombreSugerido));
  bind("copyRes", "click", () => copiarConToast(r.json));
  bind("newRes", "click", () => {
    state.result = null;
    renderNueva();
  });
}

// ---------------------------------------------------------------------------
// Pestaña: Historial
// ---------------------------------------------------------------------------
async function renderHistorial() {
  const view = $("#view");
  view.innerHTML = `<section class="card"><p class="loading">Cargando historial…</p></section>`;
  try {
    state.history = await api.listarHistorial();
  } catch (err) {
    view.innerHTML = `<section class="card"><p class="form-error">${esc(
      errMsg(err)
    )}</p></section>`;
    return;
  }
  if (state.tab !== "historial") return;

  if (state.history.length === 0) {
    view.innerHTML = `
      <section class="card empty-card">
        <div class="notice-icon">${ICON.history(28)}</div>
        <h2>Sin licencias todavía</h2>
        <p>Las licencias que emitas aparecerán acá para que puedas volver a guardarlas o copiarlas.</p>
        <button type="button" class="btn btn-primary btn-block" id="goNueva">Crear la primera</button>
      </section>`;
    bind("goNueva", "click", () => irATab("nueva"));
    return;
  }

  const hoy = hoyLocalYmd();
  view.innerHTML = `
    <div class="list-head">
      <h2 class="section-title">Historial</h2>
      <span class="muted small">${state.history.length} ${
        state.history.length === 1 ? "licencia" : "licencias"
      }</span>
    </div>
    ${state.history
      .map((e) => {
        const vencida = e.expira < hoy;
        return `
        <article class="card item-card" data-id="${esc(e.id)}">
          <div class="item-head">
            <h3>${esc(e.cliente)}</h3>
            <span class="pill ${vencida ? "pill-danger" : "pill-ok"}">${
          vencida ? "Vencida" : "Vigente"
        }</span>
          </div>
          <p class="fp mono" title="${esc(e.fingerprint)}">${esc(
          abreviarFingerprint(e.fingerprint)
        )}</p>
          <dl class="summary compact">
            <div><dt>Emitida</dt><dd>${esc(e.emitida)}</dd></div>
            <div><dt>Expira</dt><dd>${esc(e.expira)}</dd></div>
            <div><dt>Duración</dt><dd>${e.dias} días</dd></div>
          </dl>
          <p class="muted small generated-at">Generada el ${esc(e.generadaEn)}</p>
          <div class="btn-row three">
            <button type="button" class="btn btn-secondary btn-sm" data-act="guardar">${ICON.download(
              15
            )} .lic</button>
            <button type="button" class="btn btn-secondary btn-sm" data-act="copiar">${ICON.copy(
              15
            )} Copiar</button>
            <button type="button" class="btn btn-danger-ghost btn-sm" data-act="borrar">${ICON.trash(
              15
            )} Borrar</button>
          </div>
        </article>`;
      })
      .join("")}`;

  $$("[data-act]", view).forEach((btn) => {
    btn.addEventListener("click", async () => {
      const card = btn.closest(".item-card");
      const entrada = state.history.find((e) => e.id === card.dataset.id);
      if (!entrada) return;
      const accion = btn.dataset.act;
      if (accion === "guardar") {
        await guardarConToast(
          entrada.json,
          `licencia-${slugCliente(entrada.cliente)}-${entrada.expira}.lic`
        );
      } else if (accion === "copiar") {
        await copiarConToast(entrada.json);
      } else if (accion === "borrar") {
        const ok = await confirmarAccion(
          `¿Borrar la licencia de "${entrada.cliente}" del historial?`,
          {
            title: "Borrar licencia",
            kind: "warning",
            okLabel: "Borrar",
            cancelLabel: "Cancelar",
          }
        );
        if (!ok) return;
        try {
          await api.borrarHistorial(entrada.id);
          state.history = state.history.filter((e) => e.id !== entrada.id);
          toast("Licencia borrada del historial");
          renderHistorial();
        } catch (err) {
          toast(errMsg(err), "error");
        }
      }
    });
  });
}

// ---------------------------------------------------------------------------
// Pestaña: Validar
// ---------------------------------------------------------------------------
function renderValidar() {
  const view = $("#view");
  view.innerHTML = `
    <section class="card">
      <h2 class="section-title">Validar licencia</h2>
      <p class="muted">Comprobá que un archivo <code>.lic</code> fue firmado con tu clave y si sigue vigente.</p>
      <div class="btn-row">
        <button type="button" class="btn btn-secondary" id="pickLic">${ICON.file(
          16
        )} Elegir archivo .lic</button>
        <button type="button" class="btn btn-ghost" id="clearVal">Limpiar</button>
      </div>
      <label class="field field-gap">
        <span>O pegá el contenido JSON</span>
        <textarea id="valInput" rows="6" placeholder='{ "data": { ... }, "signature": "..." }' spellcheck="false" autocapitalize="off" autocomplete="off"></textarea>
      </label>
      <p class="form-error" id="valError" hidden></p>
      <button type="button" class="btn btn-primary btn-block" id="valBtn">Validar</button>
    </section>
    <div id="valResult"></div>`;

  const input = $("#valInput");

  async function ejecutarValidacion() {
    mostrarError("valError", null);
    const contenido = input.value.trim();
    if (!contenido) {
      return mostrarError("valError", "Elegí un archivo .lic o pegá su contenido JSON.");
    }
    const btn = $("#valBtn");
    setBtnBusy(btn, true, "Validando…", "Validar");
    try {
      state.validation = await api.validarLicencia(contenido);
      renderResultadoValidacion();
    } catch (err) {
      state.validation = null;
      renderResultadoValidacion();
      mostrarError("valError", errMsg(err));
    } finally {
      setBtnBusy(btn, false, "", "Validar");
    }
  }

  bind("valBtn", "click", ejecutarValidacion);
  bind("clearVal", "click", () => {
    input.value = "";
    state.validation = null;
    mostrarError("valError", null);
    renderResultadoValidacion();
  });
  bind("pickLic", "click", async () => {
    mostrarError("valError", null);
    try {
      const contenido = await elegirArchivoLicencia();
      if (contenido == null) return;
      input.value = contenido;
      await ejecutarValidacion();
    } catch (err) {
      mostrarError("valError", `No se pudo leer el archivo: ${errMsg(err)}`);
    }
  });
}

function renderResultadoValidacion() {
  const cont = $("#valResult");
  if (!cont) return;
  const r = state.validation;
  if (!r) {
    cont.innerHTML = "";
    return;
  }

  let tono;
  let icono;
  let titulo;
  let subtitulo;
  if (!r.valida) {
    tono = "danger";
    icono = ICON.warn(20);
    titulo = "Licencia inválida";
    subtitulo = r.motivo || "La firma no es válida.";
  } else if (!r.vigente) {
    tono = "warn";
    icono = ICON.warn(20);
    titulo = "Firma válida, pero vencida";
    subtitulo = r.motivo || "La licencia ha expirado.";
  } else {
    tono = "ok";
    icono = ICON.check(20);
    titulo = "Licencia válida y vigente";
    const dias = r.diasRestantes ?? 0;
    subtitulo = `Faltan ${dias} ${dias === 1 ? "día" : "días"} para que expire.`;
  }

  const d = r.valida ? r.data : null;
  cont.innerHTML = `
    <section class="card card-${tono}">
      <div class="val-head">
        <div class="val-icon val-${tono}">${icono}</div>
        <div>
          <h2>${esc(titulo)}</h2>
          <p>${esc(subtitulo)}</p>
        </div>
      </div>
      ${
        d
          ? `<dl class="summary">
              <div><dt>Cliente</dt><dd>${esc(d.cliente)}</dd></div>
              <div><dt>Fingerprint</dt><dd class="mono">${esc(d.fingerprint)}</dd></div>
              <div><dt>Emitida</dt><dd>${esc(d.emitida)}</dd></div>
              <div><dt>Expira</dt><dd>${esc(d.expira)}</dd></div>
              <div><dt>Features</dt><dd>${esc((d.features || []).join(", ") || "—")}</dd></div>
            </dl>`
          : ""
      }
      <p class="muted small note">
        La firma es auténtica si fue emitida con tu clave privada. VentaBox además comprueba
        que el fingerprint coincida con el equipo del cliente.
      </p>
    </section>`;
}

// ---------------------------------------------------------------------------
// Pestaña: Ajustes
// ---------------------------------------------------------------------------
function renderAjustes() {
  const view = $("#view");
  const k = state.key;

  if (!k.configurada) {
    view.innerHTML = `
      <section class="card">
        <h2 class="section-title">Importar clave privada</h2>
        <p class="muted">Pegá el contenido completo de <code>private_key.txt</code> (la seed Ed25519 en base64, 44 caracteres). Se guardará cifrada con tu PIN en este dispositivo.</p>
        <form id="importForm" class="form" novalidate>
          <label class="field">
            <span>Clave privada (seed base64)</span>
            <textarea id="seedInput" rows="3" placeholder="xS1h+LbomSR3E0ZvAj3M…" spellcheck="false" autocapitalize="off" autocomplete="off"></textarea>
          </label>
          <label class="field">
            <span>PIN (mínimo 4 caracteres)</span>
            <input id="pinInput" type="password" autocomplete="new-password" placeholder="Elegí un PIN" />
          </label>
          <label class="field">
            <span>Repetir PIN</span>
            <input id="pin2Input" type="password" autocomplete="new-password" placeholder="Repetí el PIN" />
          </label>
          <p class="form-error" id="importError" hidden></p>
          <button type="submit" class="btn btn-primary btn-block">Importar clave privada</button>
        </form>
      </section>
      <section class="card info-card">
        <h2 class="section-title">¿De dónde saco la clave?</h2>
        <ul class="info-list">
          <li>Es el contenido de <code>private_key.txt</code> que usa <code>index.mjs</code>.</li>
          <li>Si todavía no tenés una, podés generar un par nuevo con <code>node index.mjs generar-claves</code> y actualizar la clave pública en VentaBox.</li>
          <li>La clave nunca viaja a internet ni se incluye en el APK: solo se guarda cifrada en este teléfono.</li>
        </ul>
        <p class="muted small">VentaBox Licencias v1.0.0</p>
      </section>`;

    const form = $("#importForm");
    form.addEventListener("submit", async (e) => {
      e.preventDefault();
      mostrarError("importError", null);
      const seed = $("#seedInput").value;
      const pin = $("#pinInput").value;
      const pin2 = $("#pin2Input").value;
      if (!seed.trim()) return mostrarError("importError", "Pegá el contenido de private_key.txt.");
      if (pin.length < 4) return mostrarError("importError", "El PIN debe tener al menos 4 caracteres.");
      if (pin !== pin2) return mostrarError("importError", "Los PIN no coinciden.");

      const btn = form.querySelector('button[type="submit"]');
      setBtnBusy(btn, true, "Importando…", "Importar clave privada");
      try {
        state.key = await api.importarClave(seed, pin, false);
        toast("Clave importada y desbloqueada");
        renderView();
      } catch (err) {
        mostrarError("importError", errMsg(err));
        setBtnBusy(btn, false, "", "Importar clave privada");
      }
    });
    return;
  }

  view.innerHTML = `
    <section class="card">
      <div class="item-head">
        <h2 class="section-title">Clave privada</h2>
        <span class="pill ${k.desbloqueada ? "pill-ok" : "pill-warn"}">${
    k.desbloqueada ? "Desbloqueada" : "Bloqueada"
  }</span>
      </div>
      <div class="kv">
        <span class="kv-label">Clave pública derivada</span>
        <code class="mono block">${esc(k.publicKeyB64 || "")}</code>
        <button type="button" class="btn btn-secondary btn-sm" id="copyPub">${ICON.copy(
          15
        )} Copiar clave pública</button>
      </div>
      ${
        k.coincideVentabox
          ? `<p class="hint hint-ok">${ICON.check(16)} Coincide con la clave pública actual de VentaBox: las licencias que emitas serán aceptadas.</p>`
          : `<p class="hint hint-warn">${ICON.warn(
              16
            )} No coincide con la clave pública actual de VentaBox (PUBLIC_KEY_B64). Las licencias no serán aceptadas hasta que actualices esa constante en VentaBox.</p>`
      }
      ${
        k.desbloqueada
          ? `<button type="button" class="btn btn-secondary btn-block lock-btn" id="lockBtn">${ICON.lock(
              16
            )} Bloquear ahora</button>`
          : `<form id="unlockForm2" class="form" novalidate>
              <label class="field">
                <span>PIN para desbloquear</span>
                <input id="unlockPin2" type="password" autocomplete="off" placeholder="Tu PIN" />
              </label>
              <p class="form-error" id="unlockError2" hidden></p>
              <button type="submit" class="btn btn-primary btn-block">Desbloquear</button>
            </form>`
      }
    </section>

    <section class="card">
      <h2 class="section-title">Seguridad</h2>
      <details class="details">
        <summary>Cambiar PIN</summary>
        <form id="changePinForm" class="form" novalidate>
          <label class="field"><span>PIN actual</span><input id="pinActual" type="password" autocomplete="off" /></label>
          <label class="field"><span>PIN nuevo (mínimo 4 caracteres)</span><input id="pinNuevo" type="password" autocomplete="new-password" /></label>
          <label class="field"><span>Repetir PIN nuevo</span><input id="pinNuevo2" type="password" autocomplete="new-password" /></label>
          <p class="form-error" id="changePinError" hidden></p>
          <button type="submit" class="btn btn-primary btn-block">Cambiar PIN</button>
        </form>
      </details>
      <details class="details">
        <summary>Reemplazar clave privada</summary>
        <form id="replaceForm" class="form" novalidate>
          <p class="muted small">Reemplazar la clave cambia la clave pública derivada. No pide el PIN anterior porque tenés la seed nueva; el PIN que elijas acá será el nuevo PIN.</p>
          <label class="field"><span>Nueva clave privada (seed base64)</span><textarea id="replaceSeed" rows="3" spellcheck="false" autocapitalize="off" autocomplete="off"></textarea></label>
          <label class="field"><span>PIN nuevo</span><input id="replacePin" type="password" autocomplete="new-password" /></label>
          <label class="field"><span>Repetir PIN</span><input id="replacePin2" type="password" autocomplete="new-password" /></label>
          <p class="form-error" id="replaceError" hidden></p>
          <button type="submit" class="btn btn-primary btn-block">Reemplazar clave</button>
        </form>
      </details>
      <details class="details details-danger">
        <summary>Borrar clave del dispositivo</summary>
        <form id="deleteKeyForm" class="form" novalidate>
          <p class="muted small">Se eliminará la clave cifrada de este dispositivo. El historial de licencias no se borra. Para volver a emitir tendrás que importar <code>private_key.txt</code> otra vez.</p>
          <label class="field"><span>PIN actual para confirmar</span><input id="deletePin" type="password" autocomplete="off" /></label>
          <p class="form-error" id="deleteError" hidden></p>
          <button type="submit" class="btn btn-danger btn-block">Borrar clave</button>
        </form>
      </details>
    </section>

    <section class="card info-card">
      <h2 class="section-title">Cómo funciona</h2>
      <ul class="info-list">
        <li>Cada licencia se firma con Ed25519 usando tu clave privada; VentaBox la verifica con su clave pública integrada.</li>
        <li>La clave privada nunca se incluye en el APK: se importa en el teléfono y se guarda cifrada con Argon2id + XChaCha20-Poly1305.</li>
        <li>El PIN no se guarda en ningún lado. Si lo olvidás, reemplazá la clave importando <code>private_key.txt</code> de nuevo.</li>
        <li>La clave se bloquea sola al volver a la app después de 5 minutos en segundo plano.</li>
      </ul>
      <p class="muted small">VentaBox Licencias v1.0.0</p>
    </section>`;

  bind("copyPub", "click", () => copiarConToast(k.publicKeyB64 || ""));

  bind("lockBtn", "click", async () => {
    try {
      state.key = await api.bloquear();
      toast("Clave bloqueada");
      renderView();
    } catch (err) {
      toast(errMsg(err), "error");
    }
  });

  const unlockForm = $("#unlockForm2");
  if (unlockForm) {
    unlockForm.addEventListener("submit", async (e) => {
      e.preventDefault();
      mostrarError("unlockError2", null);
      const btn = unlockForm.querySelector('button[type="submit"]');
      setBtnBusy(btn, true, "Desbloqueando…", "Desbloquear");
      try {
        state.key = await api.desbloquear($("#unlockPin2").value);
        toast("Clave desbloqueada");
        renderView();
      } catch (err) {
        mostrarError("unlockError2", errMsg(err));
        setBtnBusy(btn, false, "", "Desbloquear");
      }
    });
  }

  const changeForm = $("#changePinForm");
  changeForm.addEventListener("submit", async (e) => {
    e.preventDefault();
    mostrarError("changePinError", null);
    const actual = $("#pinActual").value;
    const nuevo = $("#pinNuevo").value;
    const nuevo2 = $("#pinNuevo2").value;
    if (!actual) return mostrarError("changePinError", "Ingresá tu PIN actual.");
    if (nuevo.length < 4) return mostrarError("changePinError", "El PIN nuevo debe tener al menos 4 caracteres.");
    if (nuevo !== nuevo2) return mostrarError("changePinError", "Los PIN nuevos no coinciden.");
    const btn = changeForm.querySelector('button[type="submit"]');
    setBtnBusy(btn, true, "Cambiando…", "Cambiar PIN");
    try {
      state.key = await api.cambiarPin(actual, nuevo);
      toast("PIN cambiado");
      renderView();
    } catch (err) {
      mostrarError("changePinError", errMsg(err));
      setBtnBusy(btn, false, "", "Cambiar PIN");
    }
  });

  const replaceForm = $("#replaceForm");
  replaceForm.addEventListener("submit", async (e) => {
    e.preventDefault();
    mostrarError("replaceError", null);
    const seed = $("#replaceSeed").value;
    const pin = $("#replacePin").value;
    const pin2 = $("#replacePin2").value;
    if (!seed.trim()) return mostrarError("replaceError", "Pegá la nueva clave privada.");
    if (pin.length < 4) return mostrarError("replaceError", "El PIN debe tener al menos 4 caracteres.");
    if (pin !== pin2) return mostrarError("replaceError", "Los PIN no coinciden.");
    const btn = replaceForm.querySelector('button[type="submit"]');
    setBtnBusy(btn, true, "Reemplazando…", "Reemplazar clave");
    try {
      state.key = await api.importarClave(seed, pin, true);
      toast("Clave reemplazada");
      renderView();
    } catch (err) {
      mostrarError("replaceError", errMsg(err));
      setBtnBusy(btn, false, "", "Reemplazar clave");
    }
  });

  const deleteForm = $("#deleteKeyForm");
  deleteForm.addEventListener("submit", async (e) => {
    e.preventDefault();
    mostrarError("deleteError", null);
    const pin = $("#deletePin").value;
    if (!pin) return mostrarError("deleteError", "Ingresá tu PIN para confirmar.");
    const btn = deleteForm.querySelector('button[type="submit"]');
    setBtnBusy(btn, true, "Borrando…", "Borrar clave");
    try {
      state.key = await api.borrarClave(pin);
      state.result = null;
      toast("Clave borrada del dispositivo");
      renderView();
    } catch (err) {
      mostrarError("deleteError", errMsg(err));
      setBtnBusy(btn, false, "", "Borrar clave");
    }
  });
}

// ---------------------------------------------------------------------------
// Auto-bloqueo al volver de segundo plano (> 5 minutos)
// ---------------------------------------------------------------------------
function iniciarAutoBloqueo() {
  const LIMITE_MS = 5 * 60 * 1000;
  let ocultaDesde = null;
  document.addEventListener("visibilitychange", async () => {
    if (document.hidden) {
      ocultaDesde = Date.now();
      return;
    }
    if (
      ocultaDesde &&
      Date.now() - ocultaDesde > LIMITE_MS &&
      state.key.configurada &&
      state.key.desbloqueada
    ) {
      try {
        state.key = await api.bloquear();
        actualizarHeader();
        renderView();
        toast("Clave bloqueada por inactividad");
      } catch {
        /* sin cambios */
      }
    }
    ocultaDesde = null;
  });
}

// ---------------------------------------------------------------------------
// Arranque
// ---------------------------------------------------------------------------
async function init() {
  montarShell();
  await refrescarClave();
  try {
    state.history = await api.listarHistorial();
  } catch {
    state.history = [];
  }
  renderView();
  iniciarAutoBloqueo();
}

init();
