# App icon

- `gitkree.svg`: the icon (rounded square, green gradient, a git branch made of K). It is the
  source of the PNG files.
  The packages for Linux install it.
- `gitkree-<size>.png`: the window icon (256), and the icons of the
  [app for macOS](../../../doc/install.md#from-the-sources).
- `me.kevinlot.gitkree.desktop`: the entry of the app menu on Linux. `StartupWMClass` is the app id of the
  window (`APP_ID` in `src/main.rs`): a test compares them, because GNOME needs it for the icon.

The glyph is made of small K of different sizes. The SVG has one K (`id="k"`); each `<use>` line
puts it at a place, with its angle and its size. Keep the K apart: they must not touch.

Make the PNG files again after a change of the SVG (needs ImageMagick with librsvg):

```bash
for size in 32 128 256 512; do
  magick -background none gitkree.svg -resize "${size}x${size}" -strip "PNG32:gitkree-${size}.png"
done
```
