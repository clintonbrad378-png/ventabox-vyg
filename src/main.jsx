import React from "react";
import ReactDOM from "react-dom/client";
import { BrowserRouter } from "react-router-dom";
import { ToastProvider } from "./hooks/useToast";
import { LanguageProvider } from "./i18n";
import { inicializarTema } from "./utils/theme";
import { registrarErrorApp } from "./utils/errorLog";
import ErrorBoundary from "./components/ErrorBoundary";
import App from "./App";
import "./index.css";

// Último recurso visual: si el árbol de React aún no montó, pinta el error en
// #root con DOM plano y estilos inline (no depende de Tailwind, que en WebView
// viejos puede no aplicarse). Nunca debe lanzar ni pisar una app ya montada.
function pintarErrorArranque(mensaje) {
  try {
    const root = document.getElementById("root");
    if (!root || root.childElementCount > 0) return;
    root.textContent = "";
    const caja = document.createElement("div");
    caja.setAttribute(
      "style",
      "padding:16px;font-family:sans-serif;color:#fca5a5;background:#020617;min-height:100vh;"
    );
    const titulo = document.createElement("p");
    titulo.setAttribute("style", "font-weight:bold;margin:0 0 8px;color:#f87171;");
    titulo.textContent = "La aplicación no pudo iniciarse.";
    const detalle = document.createElement("p");
    detalle.setAttribute("style", "margin:0;font-size:13px;white-space:pre-wrap;word-break:break-word;");
    detalle.textContent = String(mensaje || "Error desconocido");
    caja.appendChild(titulo);
    caja.appendChild(detalle);
    root.appendChild(caja);
  } catch (_) {
    // El manejador de errores jamás debe tumbar la app.
  }
}

function reportarError(origen, motivo, mensajeAlternativo) {
  const mensaje =
    (motivo && (motivo.message || String(motivo))) || mensajeAlternativo || "Error desconocido";
  const stack = (motivo && motivo.stack) || "";
  registrarErrorApp(origen, stack ? `${mensaje}\n${stack}` : mensaje);
  pintarErrorArranque(mensaje);
}

// Se registran antes de renderizar para capturar también fallos del arranque.
window.addEventListener("error", (evento) => {
  reportarError("window", evento.error, evento.message);
});
window.addEventListener("unhandledrejection", (evento) => {
  reportarError("unhandledrejection", evento.reason);
});

// Fallback del boundary raíz: mismo espíritu que pintarErrorArranque pero como
// elemento React (no usa hooks de providers ni clases de Tailwind).
function ErrorArranque({ error }) {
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
      <p style={{ margin: "12px 0 0", fontSize: 12, color: "#94a3b8" }}>
        Cierra y vuelve a abrir la aplicación. Si el problema persiste, copia este mensaje y repórtalo.
      </p>
    </div>
  );
}

inicializarTema();

ReactDOM.createRoot(document.getElementById("root")).render(
  <React.StrictMode>
    <ErrorBoundary fallback={(error) => <ErrorArranque error={error} />}>
      <LanguageProvider>
        <ToastProvider>
          <BrowserRouter>
            <App />
          </BrowserRouter>
        </ToastProvider>
      </LanguageProvider>
    </ErrorBoundary>
  </React.StrictMode>
);
