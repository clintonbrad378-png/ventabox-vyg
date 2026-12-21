import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AlertTriangle, Banknote, Boxes, Camera, Image as ImageIcon, Loader2, Package, RefreshCw, Search, Trash2 } from "lucide-react";
import { Badge, Button, EmptyState, PageHeader } from "../components/ui";
import { useToast } from "../hooks/useToast";
import { useFotosProductos } from "../hooks/useFotosProductos";
import { useLang } from "../i18n";
import { fmt2 } from "../utils/numbers";

// Inventario de la tienda en modo lectura (Fase 1A).
// Datos: `listar_inventario_tienda` (StoreItem) y `listar_categorias`.
export default function Inventario() {
  const { t } = useLang();
  const { error } = useToast();
  const { fotos, guardar, eliminar, ocupado } = useFotosProductos();
  const [items, setItems] = useState([]);
  const [categorias, setCategorias] = useState([]);
  const [busqueda, setBusqueda] = useState("");
  const [filtroCat, setFiltroCat] = useState("");
  const [loading, setLoading] = useState(true);
  const [fallo, setFallo] = useState(null);

  const cargar = useCallback(async () => {
    setLoading(true);
    setFallo(null);
    try {
      const [inventario, cats] = await Promise.all([
        invoke("listar_inventario_tienda"),
        invoke("listar_categorias").catch(() => []),
      ]);
      setItems(Array.isArray(inventario) ? inventario : []);
      setCategorias(Array.isArray(cats) ? cats : []);
    } catch (e) {
      const msg = String(e?.message || e);
      setFallo(msg);
      error(msg);
    } finally {
      setLoading(false);
    }
  }, [error]);

  useEffect(() => {
    cargar();
  }, [cargar]);

  // Categorías de ambas fuentes: la tabla de categorías puede tener nombres
  // que aún no tienen productos en tienda y viceversa.
  const categoriasVisibles = useMemo(() => {
    const set = new Set([
      ...categorias,
      ...items.map((i) => i.categoria).filter(Boolean),
    ]);
    return [...set].sort((a, b) => a.localeCompare(b));
  }, [categorias, items]);

  const filtrados = useMemo(() => {
    const q = busqueda.trim().toLowerCase();
    return items.filter((i) => {
      const matchNombre = !q || String(i.nombre || "").toLowerCase().includes(q);
      const matchCat = !filtroCat || i.categoria === filtroCat;
      return matchNombre && matchCat;
    });
  }, [items, busqueda, filtroCat]);

  const valorVenta = useMemo(
    () => items.reduce((s, i) => s + (Number(i.precio_venta) || 0) * (Number(i.cantidad) || 0), 0),
    [items]
  );

  const hayFiltro = busqueda.trim() !== "" || filtroCat !== "";

  return (
    <div className="p-4 space-y-4">
      <PageHeader
        icon={Package}
        title={t("Inventario")}
        subtitle={t("Solo lectura: lo que hay en la tienda")}
        actions={
          <Button variant="outline" size="sm" icon={RefreshCw} onClick={cargar} disabled={loading}>
            {t("Actualizar")}
          </Button>
        }
      />

      {/* Resumen superior: productos y valor del inventario a precio de venta. */}
      <div className="grid grid-cols-2 gap-3">
        <div className="rounded-2xl border border-surface-700 bg-surface-800/50 p-4">
          <div className="flex items-center gap-2 text-[11px] font-semibold uppercase tracking-wider text-surface-500">
            <Boxes size={14} />
            {t("Productos")}
          </div>
          <p className="mt-1 text-2xl font-bold font-mono text-surface-50 tabular-nums">
            {loading ? "…" : items.length}
          </p>
          {hayFiltro && !loading && (
            <p className="text-[11px] text-surface-500">
              {t("Mostrando {visibles} de {total} productos", { visibles: filtrados.length, total: items.length })}
            </p>
          )}
        </div>
        <div className="rounded-2xl border border-success-500/30 bg-success-500/5 p-4">
          <div className="flex items-center gap-2 text-[11px] font-semibold uppercase tracking-wider text-surface-500">
            <Banknote size={14} />
            {t("Valor a precio de venta")}
          </div>
          <p className="mt-1 text-2xl font-bold font-mono text-success-400 tabular-nums">
            {loading ? "…" : `$${fmt2(valorVenta)}`}
          </p>
        </div>
      </div>

      {/* Búsqueda por nombre y filtro por categoría (chips deslizables). */}
      <div className="space-y-2">
        <div className="flex items-center gap-2 rounded-xl border border-surface-600 bg-surface-800 px-3 focus-within:border-primary-500 transition-colors">
          <Search size={16} className="shrink-0 text-surface-500" />
          <input
            value={busqueda}
            onChange={(e) => setBusqueda(e.target.value)}
            placeholder={t("Buscar por nombre...")}
            className="w-full flex-1 border-none bg-transparent py-2.5 text-sm text-surface-50 outline-none placeholder:text-surface-500"
          />
        </div>
        <div className="-mx-4 flex gap-2 overflow-x-auto px-4 pb-1">
          <button
            type="button"
            onClick={() => setFiltroCat("")}
            className={`shrink-0 rounded-full border px-3 py-1 text-xs font-medium transition-colors ${
              filtroCat === ""
                ? "border-primary-500 bg-primary-500/15 text-primary-300"
                : "border-surface-700 bg-surface-800/60 text-surface-400 active:bg-surface-700"
            }`}
          >
            {t("Todas")}
          </button>
          {categoriasVisibles.map((cat) => (
            <button
              key={cat}
              type="button"
              onClick={() => setFiltroCat(filtroCat === cat ? "" : cat)}
              className={`shrink-0 rounded-full border px-3 py-1 text-xs font-medium transition-colors ${
                filtroCat === cat
                  ? "border-primary-500 bg-primary-500/15 text-primary-300"
                  : "border-surface-700 bg-surface-800/60 text-surface-400 active:bg-surface-700"
              }`}
            >
              {cat}
            </button>
          ))}
        </div>
      </div>

      {/* Lista de tarjetas mobile-first. */}
      {loading ? (
        <div className="space-y-3">
          {[1, 2, 3, 4].map((n) => (
            <div key={n} className="h-32 animate-pulse rounded-2xl border border-surface-700 bg-surface-800/50" />
          ))}
        </div>
      ) : fallo ? (
        <div className="rounded-2xl border border-surface-700 bg-surface-800/50">
          <EmptyState
            icon={AlertTriangle}
            title={t("No se pudo cargar el inventario")}
            message={fallo}
            action={
              <Button variant="secondary" size="sm" icon={RefreshCw} onClick={cargar}>
                {t("Reintentar")}
              </Button>
            }
          />
        </div>
      ) : filtrados.length === 0 ? (
        <div className="rounded-2xl border border-surface-700 bg-surface-800/50">
          <EmptyState
            icon={Package}
            title={hayFiltro ? t("Sin resultados") : t("No hay productos en la tienda")}
            message={hayFiltro ? t("No hay resultados para tu búsqueda") : undefined}
          />
        </div>
      ) : (
        <div className="space-y-3">
          {filtrados.map((item) => {
            const cantidad = Number(item.cantidad) || 0;
            const minimo = Number(item.stock_minimo) || 0;
            const stockBajo = minimo > 0 && cantidad <= minimo;
            const foto = fotos.get(item.product_id);
            const guardandoFoto = !!ocupado[item.product_id];
            return (
              <article
                key={item.id}
                className="rounded-2xl border border-surface-700 bg-surface-800/50 p-4 shadow-sm"
              >
                <div className="flex items-start justify-between gap-3">
                  <div className="flex min-w-0 flex-1 items-start gap-3">
                    <div className="relative shrink-0">
                      {foto ? (
                        <img
                          src={foto}
                          alt=""
                          className="h-14 w-14 rounded-xl border border-surface-600 object-cover"
                        />
                      ) : (
                        <div className="flex h-14 w-14 items-center justify-center rounded-xl border border-dashed border-surface-600 bg-surface-900/40 text-surface-500">
                          <ImageIcon size={20} />
                        </div>
                      )}
                      {guardandoFoto && (
                        <span className="absolute inset-0 flex items-center justify-center rounded-xl bg-surface-950/70">
                          <Loader2 size={18} className="animate-spin text-primary-400" />
                        </span>
                      )}
                    </div>
                    <div className="min-w-0 flex-1">
                      <h3 className="truncate font-semibold text-surface-50">{item.nombre}</h3>
                      {item.categoria && (
                        <Badge variant="outline" size="sm" className="mt-1">
                          {item.categoria}
                        </Badge>
                      )}
                      <div className="mt-2 flex flex-wrap items-center gap-1.5">
                        <label
                          htmlFor={`foto-${item.product_id}`}
                          className={`inline-flex items-center gap-1 rounded-lg border border-surface-600 px-2 py-1 text-[11px] font-medium text-surface-300 transition-colors active:bg-surface-700 ${
                            guardandoFoto ? "pointer-events-none opacity-50" : ""
                          }`}
                        >
                          <Camera size={13} />
                          {foto ? t("Cambiar foto") : t("Asignar foto")}
                        </label>
                        {foto && (
                          <button
                            type="button"
                            onClick={() => eliminar(item.product_id)}
                            disabled={guardandoFoto}
                            aria-label={t("Quitar foto")}
                            className="rounded-lg border border-danger-500/30 p-1.5 text-danger-400 transition-colors active:bg-danger-500/10 disabled:opacity-50"
                          >
                            <Trash2 size={13} />
                          </button>
                        )}
                        <input
                          id={`foto-${item.product_id}`}
                          type="file"
                          accept="image/*"
                          className="sr-only"
                          onChange={(e) => {
                            const file = e.target.files?.[0];
                            e.target.value = "";
                            if (file) guardar(item.product_id, file);
                          }}
                        />
                      </div>
                    </div>
                  </div>
                  {stockBajo && (
                    <Badge variant="danger" size="sm" dot className="shrink-0">
                      {t("Stock bajo")}
                    </Badge>
                  )}
                </div>

                <div className="mt-3 grid grid-cols-2 gap-x-4 gap-y-2 text-sm">
                  <div>
                    <p className="text-[11px] font-medium text-surface-500">{t("Stock")}</p>
                    <p className={`font-mono text-xl font-bold tabular-nums ${stockBajo ? "text-danger-400" : "text-primary-400"}`}>
                      {fmt2(cantidad)}{" "}
                      <span className="text-xs font-normal text-surface-500">{item.unidad_medida}</span>
                    </p>
                  </div>
                  <div className="text-right">
                    <p className="text-[11px] font-medium text-surface-500">{t("P. Venta")}</p>
                    <p className="font-mono font-semibold text-surface-100">
                      ${fmt2(item.precio_venta)}
                    </p>
                  </div>
                  <div>
                    <p className="text-[11px] font-medium text-surface-500">{t("P. Costo")}</p>
                    <p className="font-mono text-surface-300">${fmt2(item.precio_unitario)}</p>
                  </div>
                  <div className="text-right">
                    <p className="text-[11px] font-medium text-surface-500">{t("Stock Mínimo")}</p>
                    <p className="font-mono text-surface-400">{fmt2(minimo)}</p>
                  </div>
                </div>
              </article>
            );
          })}
        </div>
      )}
    </div>
  );
}
