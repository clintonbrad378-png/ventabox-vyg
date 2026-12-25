import React from "react";
import ReactDOM from "react-dom/client";
import { ToastProvider } from "./hooks/useToast";
import { LanguageProvider } from "./i18n";
import { inicializarTema } from "./utils/theme";
import ErrorBoundary from "./components/ErrorBoundary";
import App from "./App";
import "./index.css";

// Último recurso visual: si el árbol de React aún no montó, pinta el error con
// DOM plano y estilos inline (no depende de Tailwind, que en WebView viejos
// puede no aplicarse). Nunca debe lanzar ni pisar una app ya montada.
function ErrorArranque({ error, retry }) {
  return (
    <div
      style={{
        padding: 16,
        fontFamily: "sans-serif",
        color: "#fca5a5",
        background: "#020617",
        minHeight: "100vh",
      }}
    >
      <p style={{ fontWeight: "bold", margin: "0 0 8px", color: "#f87171" }}>
        La aplicación no pudo iniciarse.
      </p>
      <p style={{ margin: 0, fontSize: 13, whiteSpace: "pre-wrap", wordBreak: "break-word" }}>
        {String((error && error.message) || error || "Error desconocido")}
      </p>
      <button
        type="button"
        onClick={retry}
        style={{
          marginTop: 12,
          padding: "8px 14px",
          borderRadius: 8,
          border: "1px solid #475569",
          background: "#1e293b",
          color: "#e2e8f0",
          fontSize: 13,
          fontWeight: 600,
          cursor: "pointer",
        }}
      >
        Reintentar
      </button>
    </div>
  );
}

inicializarTema();

ReactDOM.createRoot(document.getElementById("root")).render(
  <React.StrictMode>
    <ErrorBoundary fallback={(error, retry) => <ErrorArranque error={error} retry={retry} />}>
      <LanguageProvider>
        <ToastProvider>
          <App />
        </ToastProvider>
      </LanguageProvider>
    </ErrorBoundary>
  </React.StrictMode>
);
