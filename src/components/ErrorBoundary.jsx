import { Component } from "react";
import { useLang } from "../i18n";

function ErrorScreen({ error, onRetry }) {
  const { t } = useLang();
  return (
    <div className="flex items-center justify-center h-full p-8">
      <div className="max-w-lg rounded-2xl border border-danger-500/30 bg-danger-500/10 p-6 text-center">
        <p className="text-danger-400 font-bold text-lg mb-2">{t("Error en la página")}</p>
        <p className="text-surface-400 text-sm font-mono break-all mb-4">
          {error}
        </p>
        <button
          onClick={onRetry}
          className="px-4 py-2 rounded-xl bg-surface-700 text-surface-200 text-sm hover:bg-surface-600 transition-colors"
        >
          {t("Reintentar")}
        </button>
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

  render() {
    if (this.state.error) {
      return <ErrorScreen error={this.state.error.message} onRetry={() => this.setState({ error: null })} />;
    }
    return this.props.children;
  }
}