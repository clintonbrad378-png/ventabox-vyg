#!/usr/bin/env python3
"""VentaBox · Limpieza de datos de prueba.

Borra los datos de la base local (SQLite) y/o de la nube (Supabase),
conservando la configuración:

  Local : conserva `app_config` (contraseña, negocio, Supabase, panel, etc.).
  Nube  : conserva `consulta_pin` (PIN del panel) y `sync_state`.

Uso:
  python3 scripts/limpiar_datos.py --local
  python3 scripts/limpiar_datos.py --nube --url https://abcd1234.supabase.co
  python3 scripts/limpiar_datos.py --todo --url https://abcd1234.supabase.co

La clave `service_role` se toma de la variable de entorno
SUPABASE_SERVICE_ROLE_KEY o se pide por teclado (nunca se guarda).

IMPORTANTE: cierra la app VentaBox antes de limpiar la base local.
"""

import argparse
import datetime
import getpass
import os
import platform
import shutil
import sqlite3
import sys
import urllib.error
import urllib.request

# Hijas primero (la base local tiene PRAGMA foreign_keys=ON).
LOCAL_TABLES_ORDER = [
    "negocio_sale_items",
    "negocio_sales",
    "negocio_gastos",
    "negocio_mermas",
    "negocio_config",
    "negocio_inventory",
    "negocios",
    "sale_items",
    "movements",
    "waste",
    "store_inventory",
    "warehouse_inventory",
    "sales",
    "warehouses",
    "products",
    "business_expenses",
    "day_closures",
]

# (tabla, filtro-postgrest-que-cubre-todas-las-filas), hijas primero.
CLOUD_TABLES = [
    ("sale_items", "id=gte.0"),
    ("sales", "id=gte.0"),
    ("movements", "id=gte.0"),
    ("waste", "id=gte.0"),
    ("store_inventory", "id=gte.0"),
    ("warehouse_inventory", "id=gte.0"),
    ("products", "id=gte.0"),
    ("warehouses", "id=gte.0"),
    ("day_closures", "fecha=gte.1900-01-01"),
    ("consulta_sessions", "exp=gte.0"),
]


def locate_db() -> str:
    sistema = platform.system()
    if sistema == "Windows":
        base = os.environ.get("APPDATA", "")
        return os.path.join(base, "com.jrr.ventaboxinventory", "ventaboxinventory.db")
    if sistema == "Darwin":
        base = os.path.expanduser("~/Library/Application Support")
        return os.path.join(base, "com.jrr.ventaboxinventory", "ventaboxinventory.db")
    base = os.environ.get("XDG_DATA_HOME", os.path.expanduser("~/.local/share"))
    return os.path.join(base, "com.jrr.ventaboxinventory", "ventaboxinventory.db")


def table_exists(conn: sqlite3.Connection, name: str) -> bool:
    row = conn.execute(
        "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?", (name,)
    ).fetchone()
    return row is not None


def count_rows(conn: sqlite3.Connection, name: str) -> int:
    return conn.execute(f'SELECT COUNT(*) FROM "{name}"').fetchone()[0]


def backup_db(db_path: str) -> str:
    stamp = datetime.datetime.now().strftime("%Y%m%d-%H%M%S")
    dest = f"{db_path}.{stamp}.bak"
    shutil.copy2(db_path, dest)
    for suffix in ("-wal", "-shm"):
        extra = db_path + suffix
        if os.path.exists(extra):
            shutil.copy2(extra, dest + suffix)
    return dest


def wipe_local(db_path: str) -> dict:
    if not os.path.exists(db_path):
        raise SystemExit(f"No existe la base local: {db_path}")
    backup = backup_db(db_path)
    print(f"Respaldo local creado: {backup}")

    conn = sqlite3.connect(db_path, timeout=10)
    try:
        conn.execute("PRAGMA foreign_keys=ON")
        antes, despues = {}, {}
        for tabla in LOCAL_TABLES_ORDER:
            if not table_exists(conn, tabla):
                continue
            antes[tabla] = count_rows(conn, tabla)
            conn.execute(f'DELETE FROM "{tabla}"')
        if table_exists(conn, "sqlite_sequence"):
            conn.execute(
                "DELETE FROM sqlite_sequence WHERE name IN (%s)"
                % ",".join(f"'{t}'" for t in LOCAL_TABLES_ORDER)
            )
        conn.commit()
        conn.execute("VACUUM")
        for tabla in antes:
            despues[tabla] = count_rows(conn, tabla)
        return {"backup": backup, "antes": antes, "despues": despues}
    finally:
        conn.close()


def wipe_cloud(base_url: str, service_key: str) -> list:
    base = base_url.rstrip("/")
    resultados = []
    for tabla, filtro in CLOUD_TABLES:
        url = f"{base}/rest/v1/{tabla}?{filtro}"
        req = urllib.request.Request(
            url,
            method="DELETE",
            headers={
                "apikey": service_key,
                "Authorization": f"Bearer {service_key}",
                "Prefer": "return=minimal",
            },
        )
        try:
            with urllib.request.urlopen(req, timeout=20) as resp:
                resultados.append((tabla, f"OK ({resp.status})"))
        except urllib.error.HTTPError as e:
            if e.code == 404:
                resultados.append((tabla, "omitida (no existe en la nube)"))
            else:
                resultados.append((tabla, f"ERROR {e.code}"))
        except Exception as e:  # red, timeout, URL inválida...
            resultados.append((tabla, f"ERROR: {e}"))
    return resultados


def confirmar(mensaje: str, auto_si: bool) -> None:
    if auto_si:
        return
    print(mensaje)
    resp = input("Escribe SI para continuar: ").strip().lower()
    if resp != "si":
        raise SystemExit("Cancelado, no se borró nada.")


def main() -> None:
    parser = argparse.ArgumentParser(description="Limpia datos de prueba de VentaBox.")
    grupo = parser.add_mutually_exclusive_group(required=True)
    grupo.add_argument("--local", action="store_true", help="Solo base local (SQLite).")
    grupo.add_argument("--nube", action="store_true", help="Solo nube (Supabase).")
    grupo.add_argument("--todo", action="store_true", help="Local + nube.")
    parser.add_argument("--db", default=None, help="Ruta a ventaboxinventory.db")
    parser.add_argument("--url", default=None, help="Project URL de Supabase")
    parser.add_argument("--yes", action="store_true", help="No pedir confirmación.")
    args = parser.parse_args()

    if args.local or args.todo:
        db_path = args.db or locate_db()
        confirmar(
            f"Se BORRARÁN los datos de la base local:\n  {db_path}\n"
            "Se conserva: app_config. Se crea respaldo .bak antes.",
            args.yes,
        )
        info = wipe_local(db_path)
        total = sum(info["antes"].values())
        print(f"Local limpio: {total} filas borradas en {len(info['antes'])} tablas.")
        for tabla, n in info["antes"].items():
            print(f"  {tabla}: {n} -> {info['despues'][tabla]}")

    if args.nube or args.todo:
        url = args.url or os.environ.get("SUPABASE_URL", "")
        if not url:
            raise SystemExit("Falta --url o la variable SUPABASE_URL.")
        key = os.environ.get("SUPABASE_SERVICE_ROLE_KEY", "")
        if not key:
            key = getpass.getpass("Pega la clave service_role (no se muestra): ").strip()
        if not key:
            raise SystemExit("Sin clave no se puede limpiar la nube.")
        confirmar(
            f"Se BORRARÁN los datos espejo de la nube:\n  {url}\n"
            "Se conserva: consulta_pin, sync_state.",
            args.yes,
        )
        for tabla, estado in wipe_cloud(url, key):
            print(f"  {tabla}: {estado}")


if __name__ == "__main__":
    main()
