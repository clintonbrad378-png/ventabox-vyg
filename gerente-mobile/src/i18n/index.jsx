import { createContext, useContext, useState, useCallback } from "react";
import { translations } from "./translations";

const LanguageContext = createContext(null);

const STORAGE_KEY = "ventabox_lang";
const VALID_LANGS = ["es", "en", "pt"];

const LANGUAGE_LOCALES = {
  es: "es-MX",
  en: "en-US",
  pt: "pt-BR",
};

let patternCache = null;

function buildPatterns() {
  if (patternCache) return patternCache;
  const entries = [];
  const seen = new Set();
  const placeholdersRe = /{([A-Za-z_]+)}/g;
  for (const dict of Object.values(translations)) {
    for (const key of Object.keys(dict)) {
      if (!key.includes("{") || seen.has(key)) continue;
      seen.add(key);
      const names = [];
      const literal = key.replace(placeholdersRe, (_, name) => { names.push(name); return "\u0000"; });
      const parts = literal.split("\u0000");
      const pattern = "^" + parts.map(p => p.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("(.+?)") + "$";
      entries.push({ re: new RegExp(pattern), names, key });
    }
  }
  entries.sort((a, b) => b.key.length - a.key.length);
  patternCache = entries;
  return entries;
}

function translateRaw(msg, lang) {
  if (typeof msg !== "string") return msg;
  const dict = translations[lang] || {};
  if (dict[msg] !== undefined) return dict[msg];
  if (lang === "es") return msg;
  for (const { re, names, key } of buildPatterns()) {
    const match = msg.match(re);
    if (match) {
      let out = dict[key] ?? key;
      names.forEach((name, i) => {
        out = out.split(`{${name}}`).join(match[i + 1]);
      });
      return out;
    }
  }
  return msg;
}

export function LanguageProvider({ children }) {
  const [lang, setLangState] = useState(() => {
    try {
      const saved = localStorage.getItem(STORAGE_KEY);
      if (VALID_LANGS.includes(saved)) return saved;
    } catch (_) {}
    return "es";
  });

  const setLang = useCallback((code) => {
    if (!VALID_LANGS.includes(code)) return;
    setLangState(code);
    try {
      localStorage.setItem(STORAGE_KEY, code);
    } catch (_) {}
  }, []);

  const t = useCallback((key, params) => {
    const dict = translations[lang] || {};
    let str = dict[key] ?? key;
    if (params) {
      for (const [k, v] of Object.entries(params)) {
        str = str.split(`{${k}}`).join(String(v));
      }
    }
    return str;
  }, [lang]);

  const tr = useCallback((msg) => translateRaw(msg, lang), [lang]);

  return (
    <LanguageContext.Provider value={{ lang, setLang, t, tr }}>
      {children}
    </LanguageContext.Provider>
  );
}

export function useLang() {
  const ctx = useContext(LanguageContext);
  if (!ctx) throw new Error("useLang must be used within LanguageProvider");
  return ctx;
}

export function localeLang(lang) {
  return LANGUAGE_LOCALES[lang] || "es-MX";
}