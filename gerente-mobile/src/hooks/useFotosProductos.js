import { useCallback, useEffect, useRef, useState } from "react";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { appDataDir } from "@tauri-apps/api/path";
import { useToast } from "./useToast";
import { useLang } from "../i18n";

// Carpeta (dentro de app_data_dir) donde el backend guarda las fotos.
// Debe coincidir con CARPETA_FOTOS de src-tauri/src/fotos.rs.
const CARPETA = "fotos_productos";
// Lado máximo y calidad del JPEG que se envía al backend. Las fotos viven
// solo en el dispositivo, pero conviene que pesen poco en el teléfono.
const MAX_LADO = 512;
const CALIDAD_JPEG = 0.8;

// Lee el File como imagen decodificada (FileReader -> <img>).
function leerImagen(file) {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(new Error("No se pudo leer el archivo"));
    reader.onload = () => {
      const img = new Image();
      img.onerror = () => reject(new Error("El archivo no es una imagen válida"));
      img.onload = () => resolve(img);
      img.src = String(reader.result || "");
    };
    reader.readAsDataURL(file);
  });
}

// Redimensiona a MAX_LADO por el lado mayor y exporta JPEG ~0.8.
// Devuelve solo el base64, sin el prefijo "data:image/jpeg;base64,".
async function comprimirFoto(file) {
  const img = await leerImagen(file);
  const ancho = img.naturalWidth || img.width;
  const alto = img.naturalHeight || img.height;
  if (!ancho || !alto) throw new Error("La imagen está vacía");

  const escala = Math.min(1, MAX_LADO / Math.max(ancho, alto));
  const w = Math.max(1, Math.round(ancho * escala));
  const h = Math.max(1, Math.round(alto * escala));

  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("No se pudo procesar la imagen");
  // El JPEG no guarda transparencia: fondo blanco en vez de negro.
  ctx.fillStyle = "#ffffff";
  ctx.fillRect(0, 0, w, h);
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = "high";
  ctx.drawImage(img, 0, 0, w, h);

  const dataUrl = canvas.toDataURL("image/jpeg", CALIDAD_JPEG);
  const coma = dataUrl.indexOf(",");
  return coma >= 0 ? dataUrl.slice(coma + 1) : dataUrl;
}

// Fotos locales de producto: Map(product_id -> URL del asset) y acciones de
// guardar/eliminar con estado `ocupado` independiente por producto, para no
// bloquear la lista mientras se comprime o guarda una foto.
// Las fotos nunca se sincronizan por WiFi: solo se leen/escriben en el equipo.
export function useFotosProductos() {
  const { success, error } = useToast();
  const { t } = useLang();

  const [fotos, setFotos] = useState(() => new Map());
  const [ocupado, setOcupado] = useState({});

  // app_data_dir no cambia durante la sesión: se resuelve una sola vez.
  const dirRef = useRef(null);
  // Secuencia de cargas para que una respuesta vieja no pise a la nueva.
  const cargaSeq = useRef(0);

  const resolverBase = useCallback(async () => {
    if (!dirRef.current) {
      const dir = await appDataDir();
      dirRef.current = String(dir).replace(/[\\/]+$/, "");
    }
    return dirRef.current;
  }, []);

  // `version` (updated_at o timestamp) fuerza a recargar el asset cuando la
  // foto se reemplaza: el archivo conserva el mismo nombre para el producto.
  const urlDe = useCallback((base, archivo, version) => {
    const ruta = `${base}/${CARPETA}/${archivo}`.replace(/\\/g, "/");
    const url = convertFileSrc(ruta);
    return version ? `${url}?v=${encodeURIComponent(version)}` : url;
  }, []);

  const marcarOcupado = useCallback((id, valor) => {
    setOcupado((prev) => {
      const next = { ...prev };
      if (valor) next[id] = true;
      else delete next[id];
      return next;
    });
  }, []);

  const recargar = useCallback(async () => {
    const seq = ++cargaSeq.current;
    try {
      const [lista, base] = await Promise.all([
        invoke("listar_fotos_productos"),
        resolverBase(),
      ]);
      if (seq !== cargaSeq.current) return;
      const mapa = new Map();
      for (const f of Array.isArray(lista) ? lista : []) {
        mapa.set(Number(f.product_id), urlDe(base, f.archivo, f.updated_at));
      }
      setFotos(mapa);
    } catch (e) {
      if (seq === cargaSeq.current) error(String(e?.message || e));
    }
  }, [error, resolverBase, urlDe]);

  useEffect(() => {
    recargar();
  }, [recargar]);

  const guardar = useCallback(
    async (productId, file) => {
      if (!file) return;
      const id = Number(productId);
      marcarOcupado(id, true);
      try {
        const dataBase64 = await comprimirFoto(file);
        const ruta = await invoke("guardar_foto_producto", { productId: id, dataBase64 });
        const archivo = String(ruta).split(/[\\/]/).pop();
        const base = await resolverBase();
        setFotos((prev) => {
          const next = new Map(prev);
          next.set(id, urlDe(base, archivo, String(Date.now())));
          return next;
        });
        success(t("Foto guardada"));
      } catch (e) {
        error(String(e?.message || e));
      } finally {
        marcarOcupado(id, false);
      }
    },
    [error, success, t, marcarOcupado, resolverBase, urlDe]
  );

  const eliminar = useCallback(
    async (productId) => {
      const id = Number(productId);
      marcarOcupado(id, true);
      try {
        await invoke("eliminar_foto_producto", { productId: id });
        setFotos((prev) => {
          const next = new Map(prev);
          next.delete(id);
          return next;
        });
        success(t("Foto quitada"));
      } catch (e) {
        error(String(e?.message || e));
      } finally {
        marcarOcupado(id, false);
      }
    },
    [error, success, t, marcarOcupado]
  );

  return { fotos, recargar, guardar, eliminar, ocupado };
}
