import { useEffect, useState } from "react";

// Detecta el tamaño real del webview (ventana de escritorio redimensionable,
// tablet o móvil). Los umbrales coinciden con los de Tailwind:
// móvil < 768px (md), tablet 768–1023px (lg), escritorio >= 1024px.
const MOVIL_QUERY = "(max-width: 767.98px)";
const TABLET_QUERY = "(min-width: 768px) and (max-width: 1023.98px)";

export function useMediaQuery(query) {
  const [coincide, setCoincide] = useState(
    () => typeof window !== "undefined" && window.matchMedia(query).matches
  );

  useEffect(() => {
    const mq = window.matchMedia(query);
    const onChange = (e) => setCoincide(e.matches);
    setCoincide(mq.matches);
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, [query]);

  return coincide;
}

// Estado del dispositivo vivo (reacciona a rotaciones y redimensionado de la
// ventana): útil para el drawer del menú y para densificar layouts pequeños.
export function useDevice() {
  const esMovil = useMediaQuery(MOVIL_QUERY);
  const esTablet = useMediaQuery(TABLET_QUERY);

  return { esMovil, esTablet, esPantallaPequena: esMovil || esTablet };
}

export default useDevice;
