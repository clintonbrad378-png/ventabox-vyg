# VentaBox · Panel web de consulta (celular)

Web estática de consulta remota (solo lectura). No necesita build: se sube tal cual.

## Desplegar (Netlify, gratis)
1. Edita [`config.js`](config.js): pega la **Project URL** de Supabase
   (el resto se calcula solo; la Edge Function debe estar desplegada, ver [`../supabase/README.md`](../supabase/README.md)).
2. Entra a [netlify.com](https://netlify.com) → **Add new site → Deploy manually**.
3. Arrastra esta carpeta `panel/` (los 4 archivos: `index.html`, `style.css`, `app.js`, `config.js`).
4. Copia la URL generada (ej: `https://tu-panel.netlify.app`) y pégala en la app:
   **Configuración → Supabase · Acceso Online → Panel web → Guardar** (muestra un QR para el celular).

## Probar en local
Abre `panel/index.html` directamente en el navegador (o con `python -m http.server` en la carpeta). La Edge Function acepta peticiones desde cualquier origen (CORS abierto).

## Notas de seguridad
- El PIN lo valida la Edge Function (con rate-limit de intentos y sesiones de 12 h).
- La clave `service_role` nunca viaja a esta web: solo la app de escritorio la usa.
- Los datos son un espejo de la última sincronización de la PC.
