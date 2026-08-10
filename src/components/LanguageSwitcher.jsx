import { Languages } from "lucide-react";
import { useLang } from "../i18n";

const LANGS = [
  { code: "es", label: "ES", full: "Español" },
  { code: "en", label: "EN", full: "English" },
  { code: "pt", label: "PT", full: "Português" },
];

export default function LanguageSwitcher() {
  const { lang, setLang } = useLang();

  return (
    <div className="flex items-center gap-1" title="Idioma / Language / Idioma">
      <Languages size={14} className="text-surface-500 shrink-0" />
      {LANGS.map((l) => (
        <button
          key={l.code}
          type="button"
          title={l.full}
          aria-label={l.full}
          onClick={() => setLang(l.code)}
          className={`px-1.5 py-0.5 rounded-md text-xs font-semibold transition-colors ${
            lang === l.code
              ? "bg-primary-500/15 text-primary-400"
              : "text-surface-500 hover:text-surface-200 hover:bg-surface-800"
          }`}
        >
          {l.label}
        </button>
      ))}
    </div>
  );
}