#!/usr/bin/env node
import crypto from "crypto";
import fs from "fs";

const command = process.argv[2];

if (command === "generar-claves") {
  generarClaves();
} else if (command === "generar") {
  const args = parsearArgumentos(process.argv.slice(3));
  const dias = Number.parseInt(args.dias || "365", 10);
  const plan = normalizarPlan(args.plan || "basico");
  const cajasExtra = parsearCajasExtra(args["cajas-extra"]);
  if (
    !args.cliente ||
    !args.fingerprint ||
    !args.salida ||
    !Number.isInteger(dias) ||
    dias <= 0 ||
    !plan
  ) {
    if (args.plan && !plan) {
      console.error("--plan debe ser 'basico' o 'pro'.");
    }
    console.error("Faltan argumentos o --dias no es un entero positivo.");
    console.error(
      '  node index.mjs generar --cliente <nombre> --fingerprint <fp> [--dias 365] [--plan basico|pro] [--cajas-extra 0] --salida <archivo>'
    );
    process.exit(1);
  }
  generarLicencia(args.cliente, args.fingerprint, dias, args.salida, plan, cajasExtra);
} else {
  console.log("Uso:");
  console.log("  node index.mjs generar-claves");
  console.log(
    '  node index.mjs generar --cliente <nombre> --fingerprint <fp> [--dias 365] [--plan basico|pro] [--cajas-extra 0] --salida <archivo>'
  );
}

function normalizarPlan(valor) {
  const plan = String(valor || "")
    .trim()
    .toLowerCase()
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "");
  if (plan === "basico" || plan === "basic") return "basico";
  if (plan === "pro") return "pro";
  return null;
}

// --cajas-extra es opcional (default 0) y debe ser un entero entre 0 y u32::MAX.
function parsearCajasExtra(valor) {
  const txt = String(valor ?? "0").trim();
  const n = Number(txt);
  if (!/^\d+$/.test(txt) || !Number.isInteger(n) || n < 0 || n > 4294967295) {
    console.error("--cajas-extra debe ser un entero entre 0 y 4294967295.");
    process.exit(1);
  }
  return n;
}

// Acepta "--clave valor" y "--clave=valor".
function parsearArgumentos(argv) {
  const args = {};
  for (let i = 0; i < argv.length; i++) {
    const token = argv[i];
    const conIgual = token.match(/^--([\w-]+)=(.*)$/);
    if (conIgual) {
      args[conIgual[1]] = conIgual[2];
      continue;
    }
    const m = token.match(/^--([\w-]+)$/);
    if (m && i + 1 < argv.length) {
      args[m[1]] = argv[++i];
    }
  }
  return args;
}

// Fecha AAAA-MM-DD en hora LOCAL. toISOString() es UTC: en zonas al oeste
// de UTC, por la noche ya devuelve el día siguiente, y el validador de la
// app compara contra la fecha local del cliente.
function fmtFechaLocal(d) {
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const dia = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${dia}`;
}

// Días exactos entre dos fechas AAAA-MM-DD (en UTC para no arrastrar DST).
function diasEntre(desdeYmd, hastaYmd) {
  const [y1, m1, d1] = desdeYmd.split("-").map(Number);
  const [y2, m2, d2] = hastaYmd.split("-").map(Number);
  return Math.round((Date.UTC(y2, m2 - 1, d2) - Date.UTC(y1, m1 - 1, d1)) / 86400000);
}

function generarClaves() {
  const { publicKey, privateKey } = crypto.generateKeyPairSync("ed25519");

  const publicDer = publicKey.export({ type: "spki", format: "der" });
  const publicRaw = publicDer.subarray(-32);

  const privateDer = privateKey.export({ type: "pkcs8", format: "der" });
  const seed = privateDer.subarray(-32);

  fs.writeFileSync("private_key.txt", seed.toString("base64"));
  fs.writeFileSync("public_key.txt", publicRaw.toString("base64"));

  console.log("Claves generadas:");
  console.log(
    "  private_key.txt -> GUARDALA EN LUGAR SEGURO, no la subas a git"
  );
  console.log(
    "  public_key.txt  -> pega este contenido en src-tauri/src/license.rs (PUBLIC_KEY_B64)"
  );
}

function generarLicencia(cliente, fingerprint, dias, salida, plan = "basico", cajasExtra = 0) {
  const privateB64 = fs.readFileSync("private_key.txt", "utf8").trim();
  const seed = Buffer.from(privateB64, "base64");

  const pkcs8 = Buffer.concat([
    Buffer.from("302e020100300506032b657004220420", "hex"),
    seed,
  ]);

  const privateKey = crypto.createPrivateKey({
    key: pkcs8,
    format: "der",
    type: "pkcs8",
  });

  const hoy = new Date();
  // Mediodía local del día destino: inmune a DST y a desfases de minutos.
  const expira = new Date(hoy.getFullYear(), hoy.getMonth(), hoy.getDate() + dias, 12);

  const data = {
    cliente,
    fingerprint,
    emitida: fmtFechaLocal(hoy),
    expira: fmtFechaLocal(expira),
    // El Plan Pro se activa en la app solo si la licencia firmada incluye la
    // característica "pro". El Plan Básico conserva exactamente las features
    // históricas.
    features:
      plan === "pro"
        ? ["inventario", "reportes", "pro"]
        : ["inventario", "reportes"],
    // Cupo firmado de cajas/móviles: 0 = PC + 1 móvil. Siempre presente,
    // incluso 0, para que las licencias nuevas tengan límite explícito.
    cajas_extra: cajasExtra,
  };

  // Guardia final: lo que queda escrito debe durar exactamente lo pedido.
  // (Hubo licencias "anuales" de 4/15 días por un --dias equivocado.)
  const duracion = diasEntre(data.emitida, data.expira);
  if (duracion !== dias) {
    throw new Error(
      `Duración calculada ${duracion} días != solicitada ${dias}. No se genera la licencia.`
    );
  }

  const dataJson = JSON.stringify(data);
  const signature = crypto.sign(null, Buffer.from(dataJson), privateKey);

  const licencia = { data, signature: signature.toString("base64") };

  fs.writeFileSync(salida, JSON.stringify(licencia, null, 2));
  console.log("Licencia generada:", salida);
  console.log(`  cliente:   ${data.cliente}`);
  console.log(`  plan:      ${plan === "pro" ? "Pro" : "Básico"}`);
  console.log(`  cajas:     ${cajasExtra} extra (PC + ${cajasExtra + 1} móvil${cajasExtra === 0 ? "" : "es"})`);
  console.log(`  emitida:   ${data.emitida}`);
  console.log(`  expira:    ${data.expira} (${duracion} días)`);
}
