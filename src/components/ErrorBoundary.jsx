import { Component, useState } from "react";
import { useNavigate } from "react-router-dom";
import { useLang } from "../i18n";
import { registrarErrorApp } from "../utils/errorLog";

function ErrorScreen({ error, onRetry }) {
  const { t } = useLang();
  const navigate = useNavigate();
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

  function volverInicio() {
    onRetry();
    navigate("/");
  }

  return (
    <div className="flex items-center justify-center h-full p-8">
      <div className="max-w-lg rounded-2xl border border-danger-500/30 bg-danger-500/10 p-6 text-center">
        <p className="text-danger-400 font-bold text-lg mb-2">{t("Error en la página")}</p>
        <p className="text-surface-400 text-sm font-mono break-all mb-4">
          {error}
        </p>
        <div className="flex flex-wrap justify-center gap-3">
          <button
            onClick={onRetry}
            className="px-4 py-2 rounded-xl bg-surface-700 text-surface-200 text-sm hover:bg-surface-600 transition-colors"
          >
            {t("Reintentar")}
          </button>
          <button
            onClick={volverInicio}
            className="px-4 py-2 rounded-xl bg-primary-500/10 border border-primary-500/30 text-primary-400 text-sm hover:bg-primary-500/20 transition-colors"
          >
            {t("Volver al inicio")}
          </button>
          <button
            onClick={copiarError}
            className="px-4 py-2 rounded-xl bg-surface-800 border border-surface-600 text-surface-300 text-sm hover:bg-surface-700 transition-colors"
          >
            {copiado ? t("Error copiado") : t("Copiar error")}
          </button>
        </div>
        <p className="text-surface-600 text-xs mt-4">
          {t("Si el problema persiste, copia el error y repórtalo.")}
        </p>
      </div>
    </div>
  );
}

export default class ErrorBoundary extends Component {
  constructor(props) {
    super(props);
    this.state = { error: null };
  }

  static getDerivedStateFromError(error) {
    return { error };
  }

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
      // (LanguageProvider/ToastProvider/Router), donde ErrorScreen no puede
      // usar sus hooks. Dentro de la app se conserva la pantalla completa.
      if (this.props.fallback) {
        return this.props.fallback(this.state.error, () => this.setState({ error: null }));
      }
      return <ErrorScreen error={this.state.error.message} onRetry={() => this.setState({ error: null })} />;
    }
    return this.props.children;
  }
}
