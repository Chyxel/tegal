<p align="center">
  <img src="../resources/assets/icons/svg/tegal-ikon.svg" alt="Tegal" width="56" height="56">
  <img src="../resources/assets/icons/svg/gresik-ikon.svg" alt="Gresik" width="56" height="56">
</p>

# Tegal and Gresik Brand Assets

**Status:** available now. The official Tegal and Gresik icons and logos live under
`resources/assets/icons/`. This page lists the files, explains the naming convention, and
records how `README.md` and the other documentation use them.

## 1. Folders

| Folder | Purpose |
| --- | --- |
| `resources/assets/icons/svg` | Vector masters. Preferred for Markdown, web, and any size-dependent use. |
| `resources/assets/icons/png` | Raster exports at fixed icon sizes plus 2000 px wide logo rasters. |

## 2. Naming

| Token | Meaning |
| --- | --- |
| `tegal`, `gresik` | Which product the artwork belongs to. |
| `ikon` | Square icon without wordmark: the Tegal teapot glyph and the Gresik crown-and-`G` tile. |
| `logo` | Icon locked up with the lowercase `tegal` / `gresik` wordmark. |
| `latar-terang` | Artwork for **light** backgrounds; the wordmark is dark (`#2B1A14`). |
| `latar-gelap` | Artwork for **dark** backgrounds; the wordmark is cream (`#FFF4E2`). |

`latar`, `terang`, and `gelap` are Indonesian for "background", "light", and "dark". Keep the
file names unchanged so existing documentation links stay valid.

## 3. Files

### Tegal

| File | Artwork | Output size |
| --- | --- | --- |
| `resources/assets/icons/svg/tegal-ikon.svg` | Square icon | 128 × 128 viewBox |
| `resources/assets/icons/svg/tegal-logo-latar-terang.svg` | Logo, light backgrounds | 480 × 144 viewBox |
| `resources/assets/icons/svg/tegal-logo-latar-gelap.svg` | Logo, dark backgrounds | 480 × 144 viewBox |
| `resources/assets/icons/png/tegal-ikon-32.png` | Square icon | 32 × 32 px |
| `resources/assets/icons/png/tegal-ikon-128.png` | Square icon | 128 × 128 px |
| `resources/assets/icons/png/tegal-ikon-512.png` | Square icon | 512 × 512 px |
| `resources/assets/icons/png/tegal-ikon-1024.png` | Square icon | 1024 × 1024 px |
| `resources/assets/icons/png/tegal-logo-latar-terang.png` | Logo, light backgrounds | 2000 × 600 px |
| `resources/assets/icons/png/tegal-logo-latar-gelap.png` | Logo, dark backgrounds | 2000 × 600 px |

### Gresik

| File | Artwork | Output size |
| --- | --- | --- |
| `resources/assets/icons/svg/gresik-ikon.svg` | Square icon | 128 × 128 viewBox |
| `resources/assets/icons/svg/gresik-logo-latar-terang.svg` | Logo, light backgrounds | 530 × 144 viewBox |
| `resources/assets/icons/svg/gresik-logo-latar-gelap.svg` | Logo, dark backgrounds | 530 × 144 viewBox |
| `resources/assets/icons/png/gresik-ikon-32.png` | Square icon | 32 × 32 px |
| `resources/assets/icons/png/gresik-ikon-128.png` | Square icon | 128 × 128 px |
| `resources/assets/icons/png/gresik-ikon-512.png` | Square icon | 512 × 512 px |
| `resources/assets/icons/png/gresik-ikon-1024.png` | Square icon | 1024 × 1024 px |
| `resources/assets/icons/png/gresik-logo-latar-terang.png` | Logo, light backgrounds | 2000 × 543 px |
| `resources/assets/icons/png/gresik-logo-latar-gelap.png` | Logo, dark backgrounds | 2000 × 543 px |

## 4. Preview

| Tegal icon | Gresik icon |
| --- | --- |
| ![Tegal icon](../resources/assets/icons/svg/tegal-ikon.svg) | ![Gresik icon](../resources/assets/icons/svg/gresik-ikon.svg) |

The two logo variants differ only in wordmark color, so the dark-background versions are not
embedded here: on the light documentation background their cream wordmark would be unreadable.

## 5. Palette

| Role | Tegal | Gresik |
| --- | --- | --- |
| Icon tile / primary | `#A9461F` (terracotta) | `#1D5A6C` (deep teal) |
| Glyph and icon detail | `#FFF4E2` (cream) | `#FFF4E2` (cream) |
| Wordmark on light backgrounds | `#2B1A14` | `#2B1A14` |
| Wordmark on dark backgrounds | `#FFF4E2` | `#FFF4E2` |

## 6. Using the assets in Markdown

Scale uniformly by setting only `height` (logos) or `width`/`height` (icons), and keep the
aspect ratio. Let the `<picture>` element choose the variant for the reader's theme. The snippet
below is what `README.md` uses, so its paths are relative to the repository root:

```html
<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="resources/assets/icons/svg/tegal-logo-latar-gelap.svg">
    <source media="(prefers-color-scheme: light)" srcset="resources/assets/icons/svg/tegal-logo-latar-terang.svg">
    <img src="resources/assets/icons/svg/tegal-logo-latar-terang.svg" alt="Tegal" height="64">
  </picture>
</p>
```

Paths in `README.md` start with `resources/`; paths in `docs/*.md` start with `../resources/`.
Give every image an `alt` text naming the product: `Tegal`, `Gresik`, or `Tegal and Gresik`
for a combined header. The icons and logos used beside a heading keep the same product
name rather than an empty `alt`, so the artwork is still announced when the heading is
skipped.

Guidelines:

- Use the SVG files in documentation and on the web; use the PNG icon exports for fixed-size
  surfaces such as favicons, app icons, and store listings.
- Match the background variant to the surface: `latar-terang` on light, `latar-gelap` on dark.
- Do not recolor, crop, rotate, stretch, or add effects to the artwork.
- Keep clear space around the icon of at least one eighth of its side length.
- Prefer the logo lockup at widths of 180 px or more; below that, use the square icon.

## 7. Where the assets are used

| Document | Artwork |
| --- | --- |
| [`../README.md`](../README.md) | Tegal logo, Gresik logo (theme-aware header) |
| [`../PRD.md`](../PRD.md) | Tegal logo, Gresik logo |
| `docs/PRD.md` | Tegal logo, Gresik logo |
| [`ROADMAP.md`](ROADMAP.md) | Tegal logo, Gresik logo |
| [`GRESIK.md`](GRESIK.md) | Gresik logo |
| [`GETTING_STARTED.md`](GETTING_STARTED.md) | Tegal logo |
| [`LANGUAGE_SPEC.md`](LANGUAGE_SPEC.md) | Tegal icon |
| [`MEMORY_MODEL.md`](MEMORY_MODEL.md) | Tegal icon |
| [`COMPILER_ARCHITECTURE.md`](COMPILER_ARCHITECTURE.md) | Tegal icon |
| [`AI_TOOLING.md`](AI_TOOLING.md) | Tegal icon |
| [`BENCHMARKS.md`](BENCHMARKS.md) | Tegal icon |
| [`BOOTSTRAP.md`](BOOTSTRAP.md) | Tegal icon |
| [`PROJECT_STRUCTURE.md`](PROJECT_STRUCTURE.md) | Tegal icon, Gresik icon |
| [`DECISIONS.md`](DECISIONS.md) | Tegal icon, Gresik icon |

`AGENTS.md`, `LICENSE.md`, and the architecture decision records stay text-only. Adding an
icon to a document is optional; when one is added, follow the naming and palette rules above.
