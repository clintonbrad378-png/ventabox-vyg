import { useState, useEffect, useCallback, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { PackagePlus, RefreshCw, ArrowDownToLine, Store, Search, Trash2 } from "lucide-react";
import { parseNum } from "../utils/numbers";
import { useToast } from "@hooks/useToast";
import {
  Button, Input, Select, SectionCard,
} from "../components/ui";
import { Table, TableHeader, TableBody, TableRow, TableHead as Th, TableCell as Td } from "../components/ui/Table";

const DESTINO_TIENDA = "__tienda__";

function parseWarehouseId(destino) {
  const n = Number(destino);
  return Number.isInteger(n) && n > 0 ? n : null;
}

export default function Entrantes() {
  const { success, error } = useToast();
  const [productos, setProductos] = useState([]);
  const [almacenes, setAlmacenes] = useState([]);
  const [destino, setDestino] = useState("");
  const [productId, setProductId] = useState("");
  const [cantidad, setCantidad] = useState("");
  const [precioVenta, setPrecioVenta] = useState("");
  const [nuevoCosto, setNuevoCosto] = useState("");
  const [busqueda, setBusqueda] = useState("");
  const [loading, setLoading] = useState(true);
  const [entrando, setEntrando] = useState(false);
  const cargarToken = useRef(0);
  const esTienda = destino === DESTINO_TIENDA;
  const esDestinoEspecifico = destino !== "";

  const cargar = useCallback(async () => {
    const token = ++cargarToken.current;
    setLoading(true);
    try {
      let items;
      if (destino && destino !== DESTINO_TIENDA) {
        items = await invoke("listar_inventario_almacen", { warehouseId: parseInt(destino) });
        items = items.map(i => ({
          id: i.product_id,
          nombre: i.nombre,
          categoria: i.categoria,
          cantidad_general: i.cantidad,
          unidad_medida: i.unidad_medida,
          precio_unitario: i.precio_unitario,
        }));
      } else if (esTienda) {
        items = await invoke("listar_inventario_tienda");
        items = items.map(i => ({
          id: i.product_id,
          nombre: i.nombre,
          categoria: i.categoria,
          cantidad_general: i.cantidad,
          unidad_medida: i.unidad_medida,
          precio_unitario: i.precio_unitario,
          precio_venta: i.precio_venta,
        }));
      } else {
        items = await invoke("listar_productos");
      }
      if (token === cargarToken.current) {
        setProductos(items);
      }
    } catch (e) {
      if (token === cargarToken.current) {
        error(String(e));
      }
    } finally {
      if (token === cargarToken.current) {
        setLoading(false);
      }
    }
  }, [error, destino, esTienda]);

  useEffect(() => {
    invoke("listar_almacenes").then(setAlmacenes).catch(() => {});
  }, []);

  useEffect(() => { cargar(); }, [cargar]);

  const filtrados = productos.filter((p) =>
    p.nombre.toLowerCase().includes(busqueda.toLowerCase())
  );

  async function handleEntrar() {
    if (!productId || !cantidad) {
      error("Selecciona un producto e ingresa una cantidad");
      return;
    }
    const prod = productos.find((p) => String(p.id) === productId);
    if (!prod) {
      error("El producto seleccionado ya no está disponible. Vuelve a seleccionarlo.");
      return;
    }
    const cant = parseNum(cantidad);
    if (!(cant > 0)) {
      error("La cantidad debe ser mayor a 0");
      return;
    }
    if (esTienda && !precioVenta) {
      error("Ingresa el precio de venta para la tienda");
      return;
    }
    setEntrando(true);
    try {
      const costo = nuevoCosto ? parseNum(nuevoCosto) : null;
      if (destino && destino !== DESTINO_TIENDA) {
        const warehouseId = parseWarehouseId(destino);
        if (!warehouseId) {
          error("Destino de almacén inválido");
          return;
        }
        const res = await invoke("entrar_a_almacen", {
          input: { warehouse_id: warehouseId, product_id: prod.id, cantidad: cant, nuevo_costo: costo },
        });
        success(res);
      } else if (esTienda) {
        const res = await invoke("entrar_a_tienda", {
          input: { product_id: prod.id, cantidad: cant, precio_venta: parseNum(precioVenta), nuevo_costo: costo },
        });
        success(res);
      } else {
        const res = await invoke("entrar_producto", {
          input: { product_id: prod.id, cantidad: cant, nuevo_costo: costo },
        });
        success(res);
      }
      setCantidad("");
      setPrecioVenta("");
      setNuevoCosto("");
      await cargar();
    } catch (e) {
      error(String(e));
    } finally {
      setEntrando(false);
    }
  }

  async function descontinuar(id) {
    const label = esTienda ? "inventario tienda" : "almacén";
    if (!confirm(`¿Eliminar este producto de ${label}? El historial se conserva.`)) return;
    try {
      if (esTienda) {
        await invoke("eliminar_de_tienda", { productId: id });
      } else {
        const warehouseId = parseWarehouseId(destino);
        if (!warehouseId) {
          error("Destino de almacén inválido");
          return;
        }
        await invoke("eliminar_producto_de_almacen", { productId: id, warehouseId });
      }
      success(`Producto eliminado de ${label}`);
      cargar();
    } catch (e) {
      error(String(e));
    }
  }

  const prodSeleccionado = productos.find((p) => String(p.id) === productId);

  const destinoOptions = [
    { value: "", label: "Inventario General" },
    { value: DESTINO_TIENDA, label: "Inventario Tienda" },
    ...almacenes.map(a => ({ value: String(a.id), label: a.nombre })),
  ];

  return (
    <div className="space-y-6 h-[calc(100vh-120px)] flex flex-col">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4 shrink-0">
        <div>
          <h2 className="text-2xl font-bold text-surface-50 tracking-tight flex items-center gap-2">
            <PackagePlus size={22} strokeWidth={1.5} className="text-primary-500" />
            Entrantes
          </h2>
          <p className="text-surface-500 text-sm mt-1">Agrega stock a productos existentes</p>
        </div>
        <div className="flex gap-2">
          {esDestinoEspecifico && (
            <Button
              variant="outline"
              icon={Trash2}
              onClick={async () => {
                const label = esTienda ? "de la tienda" : "del almacén";
                if (!confirm(`¿Eliminar todos los productos con stock 0 ${label}?`)) return;
                try {
                  let count;
                  if (esTienda) {
                    count = await invoke("descontinuar_sin_stock_tienda");
                  } else {
                    const warehouseId = parseWarehouseId(destino);
                    if (!warehouseId) {
                      error("Destino de almacén inválido");
                      return;
                    }
                    count = await invoke("descontinuar_sin_stock_almacen", { warehouseId });
                  }
                  if (count > 0) {
                    success(`${count} producto(s) eliminado(s) ${label}`);
                    cargar();
                  } else {
                    success("No hay productos sin stock");
                  }
                } catch (e) { error(String(e)); }
              }}
              className="text-danger-500 border-danger-500/30 hover:bg-danger-500/10"
            >
              Limpiar sin stock
            </Button>
          )}
          <Button variant="outline" icon={RefreshCw} onClick={cargar} disabled={loading}>
            Actualizar
          </Button>
        </div>
      </div>

      <div className="flex gap-3 shrink-0">
        <Select
          value={destino}
          onChange={(e) => { setDestino(e.target.value); setProductId(""); }}
          options={destinoOptions}
          className="w-full sm:w-56"
        />
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-3 gap-6 flex-1 min-h-0">
        <SectionCard title="Registrar Entrada" icon={ArrowDownToLine} className="lg:col-span-1">
          <div className="space-y-4">
            <div className="flex items-center gap-2 bg-surface-800 rounded-xl border border-surface-600 focus-within:border-primary-500 transition-colors px-3">
              <Search size={16} className="text-surface-500 flex-shrink-0" />
              <input
                value={busqueda}
                onChange={(e) => setBusqueda(e.target.value)}
                placeholder="Buscar producto..."
                className="flex-1 bg-transparent border-none outline-none text-surface-50 text-sm py-2.5 placeholder:text-surface-500 w-full"
              />
            </div>
            <Select
              label="Producto"
              value={productId}
              onChange={(e) => { setProductId(e.target.value); setBusqueda(""); }}
              options={filtrados.map((p) => ({
                value: String(p.id),
                label: `${p.nombre} — Stock: ${p.cantidad_general} ${p.unidad_medida}`,
              }))}
              placeholder="Seleccionar..."
            />
            {prodSeleccionado && (
              <div className="text-xs text-surface-400 bg-surface-900/50 rounded-xl p-3 border border-surface-700">
                Stock actual: <span className="text-primary-500 font-mono font-semibold">{prodSeleccionado.cantidad_general} {prodSeleccionado.unidad_medida}</span>
              </div>
            )}
            <Input
              label="Cantidad a agregar"
              type="number"
              step="0.01"
              min="0.01"
              value={cantidad}
              onChange={(e) => setCantidad(e.target.value)}
              placeholder="0"
            />
            {esTienda && (
              <Input
                label="Precio de Venta"
                type="number"
                step="0.01"
                min="0.01"
                value={precioVenta}
                onChange={(e) => setPrecioVenta(e.target.value)}
                placeholder="0.00"
                required
              />
            )}
            <Input
              label="Nuevo Precio Costo (opcional)"
              type="number"
              step="0.01"
              min="0"
              value={nuevoCosto}
              onChange={(e) => setNuevoCosto(e.target.value)}
              placeholder="Dejar vacío para mantener actual"
            />
            <Button
              onClick={handleEntrar}
              disabled={!productId || !cantidad || entrando}
              className="w-full justify-center"
              icon={ArrowDownToLine}
              isLoading={entrando}
            >
              Registrar Entrada
            </Button>
          </div>
        </SectionCard>

        <SectionCard
          title={destino && destino !== DESTINO_TIENDA ? "Productos en el Almacén" : esTienda ? "Productos en Inventario Tienda" : "Productos en Inventario General"}
          icon={esTienda ? Store : PackagePlus}
          className="lg:col-span-2 flex flex-col flex-1 min-h-0"
          contentClassName="flex-1 min-h-0 flex flex-col p-6"
        >
          <div className="overflow-y-auto flex-1 min-h-0">
            <Table>
              <TableHeader>
                <TableRow>
                  <Th>Nombre</Th>
                  <Th>Categoría</Th>
                  <Th className="text-right">Stock</Th>
                  <Th className="text-right">P. Costo</Th>
                  {esTienda && <Th className="text-right">P. Venta</Th>}
                  {esDestinoEspecifico && <Th className="text-right">Acción</Th>}
                </TableRow>
              </TableHeader>
              <TableBody>
                  {filtrados.length === 0 ? (
                  <TableRow>
                    <Td colSpan={4 + (esTienda ? 1 : 0) + (esDestinoEspecifico ? 1 : 0)} className="py-8 text-center text-surface-500">
                      {busqueda ? "Sin resultados para tu búsqueda" : "No hay productos registrados"}
                    </Td>
                  </TableRow>
                ) : (
                  filtrados.map((p) => (
                    <TableRow
                      key={p.id}
                      onClick={() => { setProductId(String(p.id)); setBusqueda(""); }}
                      className="cursor-pointer hover:bg-surface-700/50 transition-colors"
                    >
                      <Td className="font-medium">{p.nombre}</Td>
                      <Td className="text-surface-500">{p.categoria || "—"}</Td>
                      <Td className="text-right font-mono text-primary-500">{p.cantidad_general} <span className="text-surface-500 text-xs">{p.unidad_medida}</span></Td>
                      <Td className="text-right font-mono">${p.precio_unitario.toFixed(2)}</Td>
                      {esTienda && (
                        <Td className="text-right font-mono text-primary-500">
                          ${p.precio_venta != null ? p.precio_venta.toFixed(2) : "—"}
                        </Td>
                      )}
                      {esDestinoEspecifico && (
                        <Td className="text-right">
                          <button
                            onClick={(e) => { e.stopPropagation(); descontinuar(p.id); }}
                            className="text-danger-500 hover:text-danger-400 transition-colors p-1"
                            title="Descontinuar producto"
                          >
                            <Trash2 size={16} />
                          </button>
                        </Td>
                      )}
                    </TableRow>
                  ))
                )}
              </TableBody>
            </Table>
          </div>
        </SectionCard>
      </div>
    </div>
  );
}
