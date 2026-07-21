import { useState, useEffect, useCallback } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ShoppingCart, Search, Minus, Plus, X, User, RefreshCw, CreditCard } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { Button, Input, Select, SectionCard, Badge } from "../components/ui";

export default function Ventas() {
  const { success, error } = useToast();
  const [inventario, setInventario] = useState([]);
  const [carrito, setCarrito] = useState([]);
  const [busqueda, setBusqueda] = useState("");
  const [filtroCat, setFiltroCat] = useState("");
  const [dependiente, setDependiente] = useState("");
  const [loading, setLoading] = useState(true);
  const [processing, setProcessing] = useState(false);

  const cargar = useCallback(async () => {
    setLoading(true);
    try {
      setInventario(await invoke("listar_inventario_tienda"));
    } catch (e) {
      error(String(e));
    } finally {
      setLoading(false);
    }
  }, [error]);

  useEffect(() => { cargar(); }, [cargar]);

  const categorias = [...new Set(inventario.map((i) => i.categoria).filter(Boolean))];

  const filtrados = inventario.filter((i) => {
    if (i.cantidad <= 0) return false;
    const matchNombre = i.nombre.toLowerCase().includes(busqueda.toLowerCase());
    const matchCat = !filtroCat || i.categoria === filtroCat;
    return matchNombre && matchCat;
  });

  function agregarAlCarrito(item) {
    setCarrito((prev) => {
      const existe = prev.find((p) => p.product_id === item.product_id);
      if (existe) {
        if (existe.cantidad >= item.cantidad) return prev;
        return prev.map((p) =>
          p.product_id === item.product_id ? { ...p, cantidad: p.cantidad + 1 } : p
        );
      }
      return [...prev, {
        product_id: item.product_id, nombre: item.nombre, cantidad: 1,
        precio_unitario: item.precio_venta, stock: item.cantidad,
      }];
    });
  }

  function cambiarCant(id, delta) {
    setCarrito((prev) =>
      prev.map((p) => {
        if (p.product_id !== id) return p;
        const nueva = p.cantidad + delta;
        if (nueva <= 0) return null;
        if (nueva > p.stock) return p;
        return { ...p, cantidad: nueva };
      }).filter(Boolean)
    );
  }

  function quitarDelCarrito(id) {
    setCarrito((prev) => prev.filter((p) => p.product_id !== id));
  }

  const total = carrito.reduce((sum, p) => sum + p.precio_unitario * p.cantidad, 0);

  async function cobrar() {
    if (carrito.length === 0) return;
    setProcessing(true);
    try {
      const items = carrito.map((p) => ({ product_id: p.product_id, cantidad: p.cantidad }));
      await invoke("crear_venta", { input: { items, dependiente: dependiente.trim() || null } });
      success(`Venta registrada. Total: $${total.toFixed(2)}`);
      setCarrito([]);
      setDependiente("");
      cargar();
    } catch (e) {
      error(String(e));
    } finally {
      setProcessing(false);
    }
  }

  return (
    <div className="flex gap-6 h-[calc(100vh-120px)] min-h-[600px]">
      <div className="flex-1 flex flex-col">
        <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4 mb-4 shrink-0">
          <div>
            <h2 className="text-2xl font-bold text-surface-50 tracking-tight flex items-center gap-2">
              <ShoppingCart size={22} strokeWidth={1.5} className="text-primary-500" />
              Ventas
            </h2>
            <p className="text-surface-500 text-sm mt-1">Punto de venta rápido</p>
          </div>
          <Button variant="outline" icon={RefreshCw} onClick={cargar} disabled={loading}>
            Actualizar
          </Button>
        </div>

        <div className="flex gap-3 mb-4 shrink-0">
          <div className="relative flex-1 max-w-md">
            <Search size={16} className="absolute left-3 top-1/2 -translate-y-1/2 text-surface-500" />
            <Input
              value={busqueda}
              onChange={(e) => setBusqueda(e.target.value)}
              placeholder="Buscar producto..."
              className="pl-10"
            />
          </div>
          <Select
            value={filtroCat}
            onChange={(e) => setFiltroCat(e.target.value)}
            options={[{ value: "", label: "Todas" }, ...categorias.map(c => ({ value: c, label: c }))]}
            className="w-full sm:w-48"
          />
        </div>

        <div className="flex-1 overflow-y-auto pr-2">
          {loading ? (
            <div className="grid grid-cols-2 gap-3">
              {[1,2,3,4,5,6,7,8].map(i => (
                <div key={i} className="animate-pulse rounded-xl border border-surface-700 bg-surface-800/50 p-4 h-28" />
              ))}
            </div>
          ) : filtrados.length === 0 ? (
            <div className="text-center py-12 text-surface-500">
              <ShoppingCart className="w-12 h-12 mx-auto mb-3 opacity-50" />
              <p>{busqueda || filtroCat ? "Sin resultados" : "No hay productos con stock"}</p>
            </div>
          ) : (
            <div className="grid grid-cols-2 gap-3">
              {filtrados.map((item) => {
                const bajoStock = item.cantidad <= (item.stock_minimo || 0) && item.stock_minimo > 0;
                return (
                <button
                  key={item.product_id}
                  onClick={() => agregarAlCarrito(item)}
                  className="rounded-xl border border-surface-700 p-4 text-left hover:border-primary-500/40 hover:bg-surface-800/50 transition-all shadow-sm hover:shadow-md"
                >
                  <p className="font-semibold text-sm">{item.nombre}</p>
                  {item.categoria && <Badge variant="outline" size="sm" className="mt-1">{item.categoria}</Badge>}
                  {bajoStock && <Badge variant="danger" size="sm" dot className="mt-1">Stock bajo</Badge>}
                  <div className="flex gap-3 mt-2 text-xs">
                    <span className="text-primary-500 font-mono font-semibold">${item.precio_venta.toFixed(2)}</span>
                    <span className="text-surface-500">Stock: {item.cantidad} {item.unidad_medida}</span>
                  </div>
                </button>
                );
              })}
            </div>
          )}
        </div>
      </div>

      <div className="w-96 flex flex-col rounded-2xl border border-surface-700 bg-surface-800/50 p-5 shadow-xl shadow-primary-500/5">
        <h3 className="text-lg font-bold text-primary-500 mb-4 flex items-center gap-2">
          <ShoppingCart size={18} strokeWidth={1.5} /> Carrito
        </h3>

        <div className="relative mb-4">
          <User size={14} className="absolute left-3 top-1/2 -translate-y-1/2 text-surface-500" />
          <Input
            value={dependiente}
            onChange={(e) => setDependiente(e.target.value)}
            placeholder="Nombre del dependiente..."
            className="pl-9"
          />
        </div>

        <div className="flex-1 overflow-y-auto space-y-2 mb-4">
          {carrito.length === 0 ? (
            <p className="text-surface-500 text-sm text-center py-8">Carrito vacío</p>
          ) : (
            carrito.map((p) => (
              <div key={p.product_id} className="bg-surface-900/50 rounded-xl p-3 flex items-center justify-between border border-surface-700/50">
                <div className="flex-1 min-w-0">
                  <p className="text-sm font-medium truncate">{p.nombre}</p>
                  <p className="text-primary-500 font-mono text-xs">${(p.precio_unitario * p.cantidad).toFixed(2)}</p>
                </div>
                <div className="flex items-center gap-2 ml-3">
                  <Button
                    variant="ghost"
                    size="icon"
                    onClick={() => cambiarCant(p.product_id, -1)}
                    aria-label="Reducir cantidad"
                    className="text-surface-500 hover:text-surface-100"
                  >
                    <Minus size={10} strokeWidth={1.5} />
                  </Button>
                  <span className="font-mono text-sm w-6 text-center">{p.cantidad}</span>
                  <Button
                    variant="ghost"
                    size="icon"
                    onClick={() => cambiarCant(p.product_id, 1)}
                    aria-label="Aumentar cantidad"
                    className="text-surface-500 hover:text-surface-100"
                  >
                    <Plus size={10} strokeWidth={1.5} />
                  </Button>
                  <Button
                    variant="ghost"
                    size="icon"
                    onClick={() => quitarDelCarrito(p.product_id)}
                    aria-label="Quitar del carrito"
                    className="text-danger-500 hover:text-danger-400 ml-1"
                  >
                    <X size={12} strokeWidth={1.5} />
                  </Button>
                </div>
              </div>
            ))
          )}
        </div>

        <div className="border-t border-surface-700 pt-4 space-y-3">
          <div className="flex justify-between text-lg">
            <span className="text-surface-300 font-medium">Total</span>
            <span className="text-primary-500 font-bold font-mono">${total.toFixed(2)}</span>
          </div>
          <Button
            onClick={cobrar}
            disabled={carrito.length === 0 || processing}
            className="w-full justify-center text-sm py-3 font-bold"
            icon={CreditCard}
            isLoading={processing}
          >
            Cobrar
          </Button>
        </div>
      </div>
    </div>
  );
}