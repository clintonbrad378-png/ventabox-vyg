import { Component, Fragment, useState } from "react";
import { registrarErrorApp } from "../utils/errorLog";

// Adaptado de la app grande: sin react-router-dom (la mini app no usa router,
// así que "Volver al inicio" se reduce a reintentar el render). No usa hooks de
// i18n para poder montarse aunque el boundary esté fuera de LanguageProvider.
function ErrorScreen({ error, onRetry }) {
  const [copiado, setCopiado] = useState(false);

  async function copiarError() {
    try {
      await navigator.clipboard.writeText(error);
      setCopiado(true);
      setTimeout(() => setCopiado(false), 2000);
    } catch {
      setCopiado(false);
    }
  }

  return (
    <div className="flex items-center justify-center h-full p-8">
      <div className="max-w-lg rounded-2xl border border-danger-500/30 bg-danger-500/10 p-6 text-center">
        <p className="text-danger-400 font-bold text-lg mb-2">Error en la página</p>
        <p className="text-surface-400 text-sm font-mono break-all mb-4">
          {error}
        </p>
        <div className="flex flex-wrap justify-center gap-3">
          <button
            onClick={onRetry}
            className="px-4 py-2 rounded-xl bg-surface-700 text-surface-200 text-sm hover:bg-surface-600 transition-colors"
          >
            Reintentar
          </button>
          <button
            onClick={copiarError}
            className="px-4 py-2 rounded-xl bg-surface-800 border border-surface-600 text-surface-300 text-sm hover:bg-surface-700 transition-colors"
          >
            {copiado ? "Error copiado" : "Copiar error"}
          </button>
        </div>
        <p className="text-surface-600 text-xs mt-4">
          Si el problema persiste, copia el error y repórtalo.
        </p>
      </div>
    </div>
  );
}

export default class ErrorBoundary extends Component {
  constructor(props) {
    super(props);
    this.state = { error: null, resetKey: 0 };
  }

  static getDerivedStateFromError(error) {
    return { error };
  }

  reintentar = () => {
    this.setState((prev) => ({ error: null, resetKey: prev.resetKey + 1 }));
  };

  componentDidCatch(error, info) {
    // Todo crash de página queda grabado en el registro de la app.
    registrarErrorApp(
      "react",
      `${error?.message || String(error)}${info?.componentStack ? ` | ${info.componentStack}` : ""}`
    );
  }

  render() {
    if (this.state.error) {
      // El fallback permite montar el boundary por fuera de los providers
      // (LanguageProvider/ToastProvider), donde ErrorScreen no puede usar sus hooks.
      if (this.props.fallback) {
        return this.props.fallback(this.state.error, this.reintentar);
      }
      return (
        <ErrorScreen
          error={this.state.error?.message || String(this.state.error)}
          onRetry={this.reintentar}
        />
      );
    }
    // La key cambia en cada reintento para remontar hijos desde cero.
    return <Fragment key={this.state.resetKey}>{this.props.children}</Fragment>;
  }
}
