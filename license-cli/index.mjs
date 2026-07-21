#!/usr/bin/env node
import crypto from "crypto";
import fs from "fs";

const command = process.argv[2];

if (command === "generar-claves") {
  generarClaves();
} else if (command === "generar") {
  const args = {};
  for (let i = 3; i < process.argv.length; i++) {
    const m = process.argv[i].match(/^--(\w+)$/);
    if (m) args[m[1]] = process.argv[++i];
  }
  generarLicencia(
    args.cliente,
    args.fingerprint,
    parseInt(args.dias || "365"),
    args.salida
  );
} else {
  console.log("Uso:");
  console.log("  node index.mjs generar-claves");
  console.log(
    '  node index.mjs generar --cliente <nombre> --fingerprint <fp> [--dias 365] --salida <archivo>'
  );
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

function generarLicencia(cliente, fingerprint, dias, salida) {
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
  const expira = new Date(hoy);
  expira.setDate(expira.getDate() + dias);

  const fmt = (d) => d.toISOString().split("T")[0];

  const data = {
    cliente,
    fingerprint,
    emitida: fmt(hoy),
    expira: fmt(expira),
    features: ["inventario", "reportes"],
  };

  const dataJson = JSON.stringify(data);
  const signature = crypto.sign(null, Buffer.from(dataJson), privateKey);

  const licencia = { data, signature: signature.toString("base64") };

  fs.writeFileSync(salida, JSON.stringify(licencia, null, 2));
  console.log("Licencia generada:", salida);
}
