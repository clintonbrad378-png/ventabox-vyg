# Instalación de dependencias en Linux

VentaBox Inventario usa Tauri v2, que en Linux necesita las librerías de
desarrollo de WebKitGTK, GLib/GTK y algunas utilidades del sistema.

## Ubuntu / Debian (probado en Ubuntu 24.04)

```bash
sudo apt update
sudo apt install -y libwebkit2gtk-4.1-dev \
  build-essential \
  curl \
  wget \
  file \
  libxdo-dev \
  libssl-dev \
  libayatana-appindicator3-dev \
  librsvg2-dev \
  pkg-config
```

> En Ubuntu 22.04 el paquete se llama `libwebkit2gtk-4.0-dev` en lugar de
> `libwebkit2gtk-4.1-dev`.

## Otras distribuciones

**Fedora:**

```bash
sudo dnf install webkit2gtk4.1-devel \
  openssl-devel \
  curl \
  wget \
  file \
  libappindicator-gtk3-devel \
  librsvg2-devel \
  libxdo-devel \
  gcc \
  gcc-c++ \
  make \
  pkgconf-pkg-config
```

**Arch Linux:**

```bash
sudo pacman -S --needed webkit2gtk-4.1 \
  base-devel \
  curl \
  wget \
  file \
  openssl \
  libappindicator-gtk3 \
  librsvg \
  xdotool \
  pkgconf
```

## Requisitos de JavaScript y Rust

Node.js y npm ya deben estar instalados. Si no:

```bash
# Opción recomendada: nvm
curl -o- https://raw.githubusercontent.com/nvm-sh/nvm/v0.40.1/install.sh | bash
nvm install 22
```

Rust (rustup):

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
```

## Después de instalar

Instala las dependencias de JavaScript del proyecto:

```bash
npm install
```

Y ejecuta la aplicación en modo desarrollo:

```bash
npm run tauri dev
```

La primera compilación de Rust puede tardar varios minutos.
