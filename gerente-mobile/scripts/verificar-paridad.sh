#!/usr/bin/env bash
# Control de deriva entre VentaBox Gerente (gerente-mobile) y la app grande.
#
# Los módulos del backend del gerente se copian VERBATIM de src-tauri/src/.
# Si la app grande cambia uno de estos archivos, la copia del gerente queda
# desfasada: re-sincroniza el archivo (cp) y vuelve a correr este script.
#
# Fuera de esta lista a propósito:
#   - sync.rs: en el gerente es un extracto mínimo (tombstones), no la copia
#     completa (el sync real es Fase 2).
#   - commands/lan.rs: en el gerente es un EXTRACTO del lado cliente WiFi
#     (descubrimiento, envío de ventas, catálogo y auto-envío). El servidor
#     HTTP, la importación de ventas y los puntos/Mi Cadena viven solo en la
#     app grande, así que no puede compararse como copia verbatim.
#
# Uso: gerente-mobile/scripts/verificar-paridad.sh
# Sale con 0 si todos los archivos coinciden y 1 si alguno difiere.

set -u

ORIGEN="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)/src-tauri/src"
COPIA="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/src-tauri/src"

ARCHIVOS=(
  applog.rs
  archivos.rs
  database.rs
  fingerprint.rs
  license.rs
  plan.rs
  util.rs
  commands/license.rs
  commands/error_log.rs
  commands/sales.rs
  commands/caja.rs
  commands/clientes.rs
  commands/inventory.rs
  commands/history.rs
  commands/settings.rs
  commands/access.rs
  commands/products.rs
  # Módulos transitivos copiados para resolver imports de la Fase 1.
  commands/pricing.rs
  commands/distribuidores.rs
)

estado=0
for archivo in "${ARCHIVOS[@]}"; do
  if diff -q "$ORIGEN/$archivo" "$COPIA/$archivo" >/dev/null 2>&1; then
    echo "OK        $archivo"
  else
    echo "DIFIERE   $archivo"
    estado=1
  fi
done

exit "$estado"
