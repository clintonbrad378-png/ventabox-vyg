// Temas de la interfaz: presets + generación de paletas personalizadas.
//
// Tailwind v4 compila las utilidades (bg-primary-600, text-surface-200, etc.)
// usando las variables CSS `--color-primary-*` y `--color-surface-*`.
// Sobrescribirlas en tiempo de ejecución sobre <html> cambia toda la app al
// instante, sin recargar. La preferencia se guarda en localStorage igual que
// el idioma o el estado del menú lateral.

const CLAVE_TEMA = "ventabox_tema";

const HEX_RE = /^#[0-9a-fA-F]{6}$/;

export const TEMA_DEFECTO = {
  preset: "azul",
  primario: "#3b82f6",
  fondo: "#020617",
  claro: false,
};

export const TEMAS_PRESET = [
  { id: "azul", nombre: "Azul clásico", primario: "#3b82f6", fondo: "#020617", claro: false },
  { id: "violeta", nombre: "Violeta", primario: "#8b5cf6", fondo: "#090514", claro: false },
  { id: "esmeralda", nombre: "Esmeralda", primario: "#10b981", fondo: "#03130d", claro: false },
  { id: "ambar", nombre: "Ámbar", primario: "#f59e0b", fondo: "#120d03", claro: false },
  { id: "rosa", nombre: "Rosa", primario: "#ec4899", fondo: "#120610", claro: false },
  { id: "cian", nombre: "Cian", primario: "#06b6d4", fondo: "#031014", claro: false },
  { id: "rojo", nombre: "Rojo", primario: "#ef4444", fondo: "#120505", claro: false },
  { id: "grafito", nombre: "Grafito", primario: "#64748b", fondo: "#09090b", claro: false },
  { id: "claro", nombre: "Claro", primario: "#2563eb", fondo: "#f1f5f9", claro: true },
];

function limitar(valor, min, max) {
  return Math.min(max, Math.max(min, valor));
}

export function normalizarHex(valor, respaldo = TEMA_DEFECTO.primario) {
  if (typeof valor === "string") {
    let v = valor.trim();
    if (/^#[0-9a-fA-F]{3}$/.test(v)) {
      v = "#" + v.slice(1).split("").map((c) => c + c).join("");
    }
    if (HEX_RE.test(v)) return v.toLowerCase();
  }
  return respaldo;
}

function hexARgb(hex) {
  const h = normalizarHex(hex, "#000000").slice(1);
  return [
    parseInt(h.slice(0, 2), 16),
    parseInt(h.slice(2, 4), 16),
    parseInt(h.slice(4, 6), 16),
  ];
}

function rgbAHex([r, g, b]) {
  return "#" + [r, g, b]
    .map((v) => limitar(Math.round(v), 0, 255).toString(16).padStart(2, "0"))
    .join("");
}

function rgbAHsl([r255, g255, b255]) {
  const r = r255 / 255;
  const g = g255 / 255;
  const b = b255 / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  if (max === min) return { h: 0, s: 0, l };
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h;
  if (max === r) h = ((g - b) / d + (g < b ? 6 : 0)) / 6;
  else if (max === g) h = ((b - r) / d + 2) / 6;
  else h = ((r - g) / d + 4) / 6;
  return { h: h * 360, s, l };
}

function hslAHex(h, s, l) {
  const hn = ((h % 360) + 360) % 360 / 360;
  const sn = limitar(s, 0, 1);
  const ln = limitar(l, 0, 1);
  if (sn === 0) {
    const v = Math.round(ln * 255);
    return rgbAHex([v, v, v]);
  }
  const q = ln < 0.5 ? ln * (1 + sn) : ln + sn - ln * sn;
  const p = 2 * ln - q;
  const canal = (t) => {
    let tt = t;
    if (tt < 0) tt += 1;
    if (tt > 1) tt -= 1;
    if (tt < 1 / 6) return p + (q - p) * 6 * tt;
    if (tt < 1 / 2) return q;
    if (tt < 2 / 3) return p + (q - p) * (2 / 3 - tt) * 6;
    return p;
  };
  return rgbAHex([
    canal(hn + 1 / 3) * 255,
    canal(hn) * 255,
    canal(hn - 1 / 3) * 255,
  ]);
}

function mezclar(hexA, hexB, cantidad) {
  const a = hexARgb(hexA);
  const b = hexARgb(hexB);
  return rgbAHex(a.map((v, i) => v + (b[i] - v) * cantidad));
}

export function esFondoClaro(hex) {
  const [r, g, b] = hexARgb(hex).map((v) => {
    const c = v / 255;
    return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
  });
  const luminancia = 0.2126 * r + 0.7152 * g + 0.0722 * b;
  return luminancia > 0.45;
}

// Genera la escala 50..950 del color de acento a partir de un único color.
// El color elegido se usa como tono 500; los demás se derivan en HSL.
function generarPrimaria(hex) {
  const base = normalizarHex(hex, TEMA_DEFECTO.primario);
  const { h, s, l } = rgbAHsl(hexARgb(base));
  const lBase = limitar(l, 0.28, 0.64);
  const pasos = [
    [50, 0.44, 0.6],
    [100, 0.37, 0.68],
    [200, 0.28, 0.78],
    [300, 0.18, 0.88],
    [400, 0.09, 0.96],
    [500, 0, 1],
    [600, -0.07, 0.94],
    [700, -0.13, 0.88],
    [800, -0.2, 0.82],
    [900, -0.27, 0.78],
    [950, -0.36, 0.74],
  ];
  const paleta = {};
  for (const [paso, deltaL, factorS] of pasos) {
    paleta[paso] = hslAHex(h, limitar(s * factorS, 0, 1), limitar(lBase + deltaL, 0.05, 0.97));
  }
  return paleta;
}

// Genera la escala 50..950 de superficies a partir del color de fondo.
// En tema oscuro: 950 es el fondo y los tonos suben en luminosidad hacia el
// texto claro. En tema claro se invierte: 950 es el fondo claro y 50 el texto
// oscuro, manteniendo el mismo significado de las clases existentes.
function generarSuperficies(fondoHex, claro) {
  const fondo = normalizarHex(fondoHex, TEMA_DEFECTO.fondo);
  if (claro) {
    const tinta = "#0f172a";
    return {
      50: tinta,
      100: mezclar(fondo, tinta, 0.92),
      200: mezclar(fondo, tinta, 0.84),
      300: mezclar(fondo, tinta, 0.74),
      400: mezclar(fondo, tinta, 0.62),
      500: mezclar(fondo, tinta, 0.48),
      600: mezclar(fondo, tinta, 0.3),
      700: mezclar(fondo, tinta, 0.15),
      800: mezclar(fondo, tinta, 0.07),
      900: mezclar(fondo, "#ffffff", 0.72),
      950: fondo,
    };
  }

  const { h, s, l } = rgbAHsl(hexARgb(fondo));
  // El perfil de luminosidades/saturaciones imita la escala slate de
  // Tailwind, pero heredando el matiz del fondo elegido.
  const pasos = [
    [950, 0, 1],
    [900, 0.06, 0.62],
    [800, 0.115, 0.43],
    [700, 0.21, 0.33],
    [600, 0.3, 0.25],
    [500, 0.42, 0.21],
    [400, 0.6, 0.27],
    [300, 0.79, 0.36],
    [200, 0.86, 0.42],
    [100, 0.91, 0.5],
    [50, 0.94, 0.5],
  ];
  const paleta = {};
  for (const [paso, deltaL, factorS] of pasos) {
    paleta[paso] = hslAHex(h, limitar(s * factorS, 0, 1), limitar(l + deltaL, 0.02, 0.985));
  }
  return paleta;
}

export function normalizarTema(tema) {
  const entrada = tema && typeof tema === "object" ? tema : TEMA_DEFECTO;
  const preset = TEMAS_PRESET.find((p) => p.id === entrada.preset);
  if (preset) {
    return {
      preset: preset.id,
      primario: preset.primario,
      fondo: preset.fondo,
      claro: preset.claro,
    };
  }
  const fondo = normalizarHex(entrada.fondo, TEMA_DEFECTO.fondo);
  return {
    preset: "custom",
    primario: normalizarHex(entrada.primario, TEMA_DEFECTO.primario),
    fondo,
    claro: esFondoClaro(fondo),
  };
}

// El tema por defecto conserva exactamente la paleta original de la app
// (Tailwind blue + slate) para que actualizar no cambie el aspecto de nadie.
// Los demás temas y los colores personalizados se generan a partir de su
// color principal y de fondo.
const PALETA_AZUL_CLASICO = {
  primaria: {
    50: "#eff6ff",
    100: "#dbeafe",
    200: "#bfdbfe",
    300: "#93c5fd",
    400: "#60a5fa",
    500: "#3b82f6",
    600: "#2563eb",
    700: "#1d4ed8",
    800: "#1e40af",
    900: "#1e3a8a",
    950: "#172554",
  },
  superficies: {
    50: "#f8fafc",
    100: "#f1f5f9",
    200: "#e2e8f0",
    300: "#cbd5e1",
    400: "#94a3b8",
    500: "#64748b",
    600: "#475569",
    700: "#334155",
    800: "#1e293b",
    900: "#0f172a",
    950: "#020617",
  },
};

export function obtenerPaletasTema(tema) {
  const normalizado = normalizarTema(tema);
  if (normalizado.preset === "azul") {
    return {
      primaria: { ...PALETA_AZUL_CLASICO.primaria },
      superficies: { ...PALETA_AZUL_CLASICO.superficies },
    };
  }
  return {
    primaria: generarPrimaria(normalizado.primario),
    superficies: generarSuperficies(normalizado.fondo, normalizado.claro),
  };
}

export function aplicarTema(tema) {
  if (typeof document === "undefined") return;
  const normalizado = normalizarTema(tema);
  const { primaria, superficies } = obtenerPaletasTema(normalizado);
  const root = document.documentElement;

  for (const [paso, valor] of Object.entries(primaria)) {
    root.style.setProperty(`--color-primary-${paso}`, valor);
  }
  for (const [paso, valor] of Object.entries(superficies)) {
    root.style.setProperty(`--color-surface-${paso}`, valor);
  }

  // Las variantes `dark:` de Tailwind siguen la clase .dark (theme.css), no
  // solo la preferencia del sistema operativo.
  root.classList.toggle("dark", !normalizado.claro);
  root.style.colorScheme = normalizado.claro ? "light" : "dark";

  const meta = document.querySelector('meta[name="theme-color"]');
  if (meta) meta.setAttribute("content", superficies[950]);
}

export function obtenerTemaGuardado() {
  try {
    if (typeof localStorage !== "undefined") {
      const raw = localStorage.getItem(CLAVE_TEMA);
      if (raw) {
        const guardado = JSON.parse(raw);
        if (guardado && typeof guardado === "object") {
          return normalizarTema(guardado);
        }
      }
    }
  } catch {
    // Sin almacenamiento o JSON inválido: se usa el tema por defecto.
  }
  return normalizarTema(TEMA_DEFECTO);
}

export function guardarTema(tema) {
  const normalizado = normalizarTema(tema);
  try {
    if (typeof localStorage !== "undefined") {
      localStorage.setItem(CLAVE_TEMA, JSON.stringify(normalizado));
    }
  } catch {
    // Aunque no se pueda persistir, el tema se aplica en esta sesión.
  }
  aplicarTema(normalizado);
  return normalizado;
}

export function inicializarTema() {
  aplicarTema(obtenerTemaGuardado());
}

export function esPresetActivo(tema, preset) {
  return !!tema && tema.preset === preset.id;
}
