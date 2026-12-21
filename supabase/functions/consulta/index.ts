// ============================================================
// VentaBox · Edge Function "consulta"
// Único punto de acceso del celular a los datos del negocio.
//
//   POST login  { "action": "login", "pin": "1234" }
//        -> { "token": "...", "exp": 1234567890 }
//   POST query  { "action": "query", "token": "...",
//                 "table": "products", "qs": "select=*" }
//        -> [ { ...filas } ]
//
// Solo la PC (service role) escribe en consulta_pin.
// ============================================================

// La app (src-tauri/src/commands/sync.rs) guarda el PIN con bcrypt.
// bcryptjs es puro JS y corre en el runtime de Supabase Edge Functions.
import bcrypt from "npm:bcryptjs@2.4.3";

const ALLOWED_TABLES = new Set([
  "products",
  "store_inventory",
  "movements",
  "sales",
  "sale_items",
  "day_closures",
  "warehouses",
  "warehouse_inventory",
  "waste",
]);

const SESSION_TTL_SECS = 12 * 3600; // 12 horas
const MAX_QUERY_LEN = 300;

const corsHeaders = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Headers":
    "authorization, x-client-info, apikey, content-type",
};

function json(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json", ...corsHeaders },
  });
}

async function sha256Hex(text: string): Promise<string> {
  const data = new TextEncoder().encode(text);
  const digest = await crypto.subtle.digest("SHA-256", data);
  return [...new Uint8Array(digest)]
    .map((b) => b.toString(16).padStart(2, "0"))
    .join("");
}

// Verifica el PIN contra el hash almacenado por la app.
// - bcrypt (`$2a$`/`$2b$`/`$2y$`): formato actual (sync.rs sube el hash bcrypt).
// - SHA-256 hex de 64 caracteres: ruta legacy de versiones anteriores.
async function verifyPin(pin: string, stored: string): Promise<boolean> {
  if (/^\$2[aby]\$/.test(stored)) {
    try {
      return await bcrypt.compare(pin, stored);
    } catch {
      return false;
    }
  }
  if (/^[0-9a-f]{64}$/i.test(stored)) {
    const inputHash = await sha256Hex(pin);
    return inputHash === stored.toLowerCase();
  }
  return false;
}

function randomHex(bytes = 32): string {
  const arr = new Uint8Array(bytes);
  crypto.getRandomValues(arr);
  return [...arr].map((b) => b.toString(16).padStart(2, "0")).join("");
}

async function fetchJson(url: string, init?: RequestInit): Promise<unknown> {
  const res = await fetch(url, init);
  if (!res.ok) {
    const text = await res.text().catch(() => "");
    throw new Error(`HTTP ${res.status}: ${text.slice(0, 200)}`);
  }
  return res.json();
}

async function login(pin: string): Promise<Response> {
  if (typeof pin !== "string" || pin.length < 4) {
    return json({ error: "PIN inválido" }, 400);
  }
  const supabaseUrl = Deno.env.get("SUPABASE_URL") ?? "";
  const serviceKey = Deno.env.get("SUPABASE_SERVICE_ROLE_KEY") ?? "";
  if (!supabaseUrl || !serviceKey) {
    return json({ error: "Servidor mal configurado" }, 500);
  }

  // Obtener el hash almacenado por la app (service role)
  const rows = (await fetchJson(
    `${supabaseUrl}/rest/v1/consulta_pin?select=pin_hash&id=eq.current`,
    {
      headers: {
        apikey: serviceKey,
        Authorization: `Bearer ${serviceKey}`,
      },
    },
  ).catch(() => [])) as Array<{ pin_hash: string }>;

  const stored = rows[0]?.pin_hash;
  if (!stored) {
    return json({ error: "PIN no configurado en el sistema" }, 403);
  }

  if (!(await verifyPin(pin, stored))) {
    return json({ error: "PIN incorrecto" }, 403);
  }

  // Crear sesión
  const token = randomHex();
  const tokenHash = await sha256Hex(token);
  const exp = Math.floor(Date.now() / 1000) + SESSION_TTL_SECS;

  await fetchJson(
    `${supabaseUrl}/rest/v1/consulta_sessions?on_conflict=token_hash`,
    {
      method: "POST",
      headers: {
        apikey: serviceKey,
        Authorization: `Bearer ${serviceKey}`,
        "Content-Type": "application/json",
        Prefer: "resolution=merge-duplicates,return=minimal",
      },
      body: JSON.stringify([{ token_hash: tokenHash, exp }]),
    },
  ).catch(() => {});

  return json({ token, exp });
}

async function query(token: string, table: string, qs: string): Promise<Response> {
  const supabaseUrl = Deno.env.get("SUPABASE_URL") ?? "";
  const serviceKey = Deno.env.get("SUPABASE_SERVICE_ROLE_KEY") ?? "";
  if (!supabaseUrl || !serviceKey) {
    return json({ error: "Servidor mal configurado" }, 500);
  }
  if (typeof token !== "string" || !token) {
    return json({ error: "Sesión requerida" }, 401);
  }
  if (!ALLOWED_TABLES.has(table)) {
    return json({ error: "Tabla no permitida" }, 400);
  }
  if (typeof qs !== "string" || qs.length > MAX_QUERY_LEN) {
    return json({ error: "Consulta inválida" }, 400);
  }

  const tokenHash = await sha256Hex(token);
  const rows = (await fetchJson(
    `${supabaseUrl}/rest/v1/consulta_sessions?select=exp&token_hash=eq.${tokenHash}`,
    {
      headers: {
        apikey: serviceKey,
        Authorization: `Bearer ${serviceKey}`,
      },
    },
  ).catch(() => [])) as Array<{ exp: number }>;

  const session = rows[0];
  if (!session) {
    return json({ error: "Sesión inválida" }, 401);
  }
  const now = Math.floor(Date.now() / 1000);
  if (session.exp < now) {
    return json({ error: "Sesión expirada" }, 401);
  }

  const url = `${supabaseUrl}/rest/v1/${table}?${qs}`;
  const data = await fetchJson(url, {
    headers: {
      apikey: serviceKey,
      Authorization: `Bearer ${serviceKey}`,
    },
  });
  return json(data);
}

Deno.serve(async (req) => {
  if (req.method === "OPTIONS") {
    return new Response("ok", { headers: corsHeaders });
  }
  try {
    const body = await req.json().catch(() => ({}));
    const action = body.action;

    if (action === "login") {
      return await login(body.pin);
    }
    if (action === "query") {
      return await query(body.token, body.table, body.qs);
    }
    return json({ error: "Acción desconocida" }, 400);
  } catch (e) {
    return json({ error: String(e) }, 500);
  }
});
