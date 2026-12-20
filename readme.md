# Micelio

Proyecto web en **Rust** compilado a **WebAssembly (WASM)** con **Trunk**, configurado para desplegarse automáticamente en **GitHub Pages** desde **NMFT Studio**.

## Enlaces

- **Sitio en GitHub Pages:** [https://nmftstudio.github.io/miscelio/](https://nmftstudio.github.io/miscelio/)
- **Repositorio:** [https://github.com/nmftstudio/miscelio](https://github.com/nmftstudio/miscelio)

## Estado y notas del repositorio

- El nombre del paquete en el proyecto es `micelio` (según los artefactos `micelio.wasm`, `micelio.js` y `Cargo.toml` / `Cargo.lock` incluidos en el paquete), mientras que el repositorio y la URL pública usan `miscelio`.
- Para que el workflow de GitHub Actions compile desde cero, el repositorio debe contar con el código fuente en `src/lib.rs`, `Cargo.toml`, `Cargo.lock`, `index.html` y `.github/workflows/deploy.yml`.
- Las carpetas `target/` y `dist/` se generan durante la compilación y no deben versionarse ni subirse al repositorio.

## Estructura del proyecto

```text
.
├── .github/
│   └── workflows/
│       └── deploy.yml                  # Compilación release con Trunk y deploy a Pages
├── src/
│   └── lib.rs                          # Código fuente principal en Rust (~16 KB)
├── Cargo.toml                          # Metadatos y dependencias del crate
├── Cargo.lock                          # Fijación exacta de dependencias
└── index.html                          # Plantilla HTML base (~485 B)
```

## Desarrollo local

### Requisitos

- [Rust](https://www.rust-lang.org/) (`rustc` / `cargo`)
- Target `wasm32-unknown-unknown`
- [Trunk](https://trunkrs.dev/)

```bash
rustup target add wasm32-unknown-unknown
cargo install trunk
```

### Ejecutar en desarrollo

```bash
trunk serve
```

### Compilar para producción

```bash
trunk build --release --public-url /miscelio/
```

La salida compilada se genera en `dist/` (con `index.html` y los archivos `micelio-*.js` y `micelio-*_bg.wasm`).

## Despliegue automático (GitHub Actions)

El archivo `.github/workflows/deploy.yml` se ejecuta en cada `push` a la rama `main`:

1. Descarga el código con `actions/checkout@v4`.
2. Instala el toolchain estable de Rust con el target `wasm32-unknown-unknown` (`dtolnay/rust-toolchain@stable`).
3. Instala Trunk (`jetli/trunk-action@v0.5.0`, `version: latest`).
4. Ejecuta `trunk build --release --public-url /miscelio/`.
5. Sube `dist/` como artefacto (`actions/upload-pages-artifact@v3`) y publica en GitHub Pages (`actions/deploy-pages@v4`).

### Configuración en GitHub

1. En **Settings → Pages → Build and deployment → Source**, seleccionar **GitHub Actions**.
2. Verificar en la pestaña **Actions** que el workflow `Deploy` termine en verde.

## Autoría

- **NMFT Studio**
