# Fonts

- `Inter-Regular.ttf`, `Inter-SemiBold.ttf`: the font of the texts, [Inter](https://github.com/rsms/inter) 4.1.
- `Inter-LICENSE.txt`: its license, the SIL Open Font License 1.1. The packages install it.

The files do not have the private characters of Inter (U+E000 to U+F8FF): the icons of Phosphor use the same
ones. Make them again from a new version of Inter (needs `hb-subset`, of HarfBuzz):

```bash
for weight in Regular SemiBold; do
  hb-subset --unicodes='0000-DFFF,F900-10FFFF' --output-file="Inter-${weight}.ttf" \
    "/usr/share/fonts/rsms-inter-fonts/Inter-${weight}.ttf"
done
```
