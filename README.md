<img src="docs/icon.png" width="128" alt="">

# Circuit Quick Look

Select a KiCad board, schematic, footprint or symbol library in Finder, press
Space, and look at it. Zoom and move with a mouse or a trackpad, switch layers,
and see the board from both sides. Free and open source.

![A board with its list of layers](docs/board.png)

![A schematic](docs/schematic.png)

This is an independent project. It is not affiliated with or endorsed by KiCad.

[Türkçe](#türkçe)

## What it shows

| File | Extension | What you see |
| --- | --- | --- |
| Board | `.kicad_pcb` | Copper, filled zones, tracks, arcs, vias, pads of every shape, drills, silkscreen, outline, texts, dimensions; front and back |
| Schematic | `.kicad_sch` | Symbols, wires, buses, labels, sheets, texts, pictures, page frame and title block |
| Footprint | `.kicad_mod` | Pads with numbers, drawings, texts |
| Symbol library | `.kicad_sym` | A list of the symbols; the chosen one with all of its units, pins, names and numbers |

Files of KiCad 5 to 10 open; before KiCad 6, this means boards and footprints. Finder also gets thumbnails.

The list of layers shows and hides each layer. Option-click a layer to see it
alone, and Option-click it again to get the others back. The view is sharp at
every zoom, and it follows the light or dark look of macOS.

### What it does not do

- The older `.sch` and `.lib` files, from before KiCad 6, are not supported.
- A sheet inside a schematic is shown as a box. Its contents are in a file of
  their own, and Quick Look may only read the file that you select.
- Drawing sheets of your own (`.kicad_wks`) are not used; the page gets a plain frame.
- Zones are shown as they were last filled and saved.
- Texts use the app's own simple letters, so they can look a little different
  from those in KiCad. Texts with a font of their own use a similar font of macOS.
- There is no 3D view of the board.

## Install

Needs macOS 10.15 or later. One app runs on both Intel and Apple Silicon Macs.

### With Homebrew

```bash
brew install --cask furkansariboga/tap/circuit-quick-look
```

```bash
open "/Applications/Circuit Quick Look.app"
```

**Open the app once after you install it, and once after each update**, as above.
This tells macOS about the Quick Look extension. Without it, the preview can be
missing. Homebrew does not run on macOS 10.15. There, use the zip.

The app is not notarized. The [cask](https://github.com/furkansariboga/homebrew-tap)
removes the quarantine mark of the download from this app, so Gatekeeper does
not check it. If you do not want this, use the zip.

To update:

```bash
brew upgrade --cask circuit-quick-look
```

```bash
open "/Applications/Circuit Quick Look.app"
```

To uninstall:

```bash
brew uninstall --cask circuit-quick-look
```

### With the zip

1. Download `CircuitQuickLook-….zip` from the [releases](../../releases) and open it.
2. Move **Circuit Quick Look** to your Applications folder.
3. Open the app once. This tells macOS about the Quick Look extension. Do this
   again after each update.
4. Select a KiCad file in Finder and press Space.

The app is not notarized, because that needs a paid Apple account. If macOS
refuses to open it, choose **Open Anyway** in System Settings > Privacy &
Security, or run this in Terminal:

```bash
xattr -dr com.apple.quarantine "/Applications/Circuit Quick Look.app"
```

## Controls

| | Trackpad | Mouse |
| --- | --- | --- |
| Move | Two fingers, or click and drag | Drag |
| Zoom | Pinch, or Option + two fingers | Wheel, or Option-drag |
| Show everything | Double-click, or double-tap with two fingers | Double-click |

The bar at the bottom shows and hides the list, turns a board over, and zooms.

The app offers itself only as an extra viewer. If KiCad or another editor for
these files is installed, a double-click still opens them there.

## If the preview does not appear

- Open the app. It says whether the extension is active.
- Another app can give your files its own type. See which type macOS uses:

  ```bash
  mdls -name kMDItemContentType board.kicad_pcb
  ```

  If Circuit Quick Look does not know that type, please open an issue that names it.
- Restart Quick Look:

  ```bash
  qlmanage -r
  ```

## Privacy and safety

The app does not use the network. The extensions run in the macOS sandbox and
can only read the file that is shown. The reader is written in Rust, with unsafe
code only at the border to C, and it has limits on size, depth and work. The
tests also read damaged files.

## Build

Needs Xcode or its command line tools, Rust (with `rustup`), Python 3 and CMake.

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
```

```bash
scripts/build.sh
```

This builds, runs the tests, and writes the app and the zip to `dist/`.
`scripts/install.sh` installs that app for your user account.
`scripts/uninstall.sh` removes it.

| Folder | What it holds |
| --- | --- |
| `core/` | Reader, geometry, letters, camera and drawing without a graphics card, in Rust |
| `mac/` | App, preview extension and thumbnail extension, in Objective-C++ with Metal |
| `samples/` | Example files, made by `samples/make_samples.py` |
| `packaging/icon/` | The app icon; `scripts/make-icon.sh` makes it |
| `tests/` | Tests of the app |

The reader was written from the public
[file format documentation](https://dev-docs.kicad.org/en/file-formats/). It has
no code, letters, libraries or example files of KiCad in it.

`tests/verify_quicklook.py` checks the installed extension inside the system's
Quick Look. It needs a build with `-DCIR_DIAGNOSTICS=ON`: then it checks that the
drawing stays still. With `-DCIR_SELF_TEST=ON` too, that build sends itself mouse
and trackpad events, to check zoom and move.

macOS 10.15 is the build target, but no test has run on a 10.15 machine yet.
Reports are welcome.

## Contact

Report problems in the [issues](../../issues), or write to furkansaribogaci@gmail.com.

## License

[MIT](LICENSE). The app includes the Rust standard library; see
[third_party/NOTICES.md](third_party/NOTICES.md). The app shows all licenses from
its About window.

## Türkçe

Finder'da bir KiCad kartı, şeması, ayak izi veya sembol kütüphanesi seçin ve boşluk
tuşuna basın. Fare veya trackpad ile yakınlaştırıp taşıyabilir, katmanları açıp
kapatabilir, karta iki yüzünden bakabilirsiniz. Ücretsiz ve açık kaynaktır.

Bu bağımsız bir projedir. KiCad ile bağlantılı değildir ve KiCad tarafından onaylanmamıştır.

**Dosyalar:** `.kicad_pcb`, `.kicad_sch`, `.kicad_mod`, `.kicad_sym`. KiCad 5'ten 10'a
kadar olan dosyalar açılır; KiCad 6'dan öncesi için yalnız kart ve ayak izi. Finder'da
küçük resimler de görünür.

**Kurulum** (macOS 10.15 ve sonrası, Intel ve Apple Silicon için tek uygulama):

Homebrew ile:

```bash
brew install --cask furkansariboga/tap/circuit-quick-look
```

```bash
open "/Applications/Circuit Quick Look.app"
```

**Uygulamayı kurduktan sonra ve her güncellemeden sonra bir kez açın.** macOS, Quick
Look eklentisini böyle bulur; açmazsanız önizleme görünmeyebilir. Homebrew macOS
10.15'te çalışmaz, orada zip dosyasını kullanın.

Uygulama Apple tarafından onaylanmış (notarized) değildir.
[Cask](https://github.com/furkansariboga/homebrew-tap), indirme sırasında konan
karantina işaretini bu uygulamadan kaldırır, bu yüzden Gatekeeper onu denetlemez.
Bunu istemiyorsanız zip dosyasını kullanın.

- Güncelleme: `brew upgrade --cask circuit-quick-look`, sonra uygulamayı bir kez açın.
- Kaldırma: `brew uninstall --cask circuit-quick-look`

Zip ile:

1. [Sürümler](../../releases) sayfasından zip dosyasını indirip açın.
2. **Circuit Quick Look** uygulamasını Uygulamalar klasörüne taşıyın.
3. Uygulamayı bir kez açın; her güncellemeden sonra da yineleyin. macOS izin vermezse
   Sistem Ayarları > Gizlilik ve Güvenlik bölümünde **Yine de Aç** seçeneğini kullanın.
4. Finder'da bir KiCad dosyası seçip boşluk tuşuna basın.

**Kullanım:** Taşımak için sürükleyin ya da trackpad'de iki parmağınızı kaydırın.
Yakınlaştırmak için iki parmağınızı açıp kapatın, fare tekerleğini çevirin ya da
Option tuşuyla sürükleyin. Çift tıklama hepsini gösterir. Listede bir katmana Option
ile tıklarsanız yalnız o katman görünür; yeniden tıklarsanız ötekiler geri gelir.

**Yapamadıkları:** KiCad 6'dan önceki `.sch` ve `.lib` dosyaları desteklenmez. Şema
içindeki alt sayfalar kutu olarak görünür, çünkü içerikleri ayrı dosyalardadır. Özel
sayfa çerçeveleri (`.kicad_wks`) kullanılmaz. Bakır alanlar son kaydedildikleri
gibi görünür. Yazılar uygulamanın kendi sade harfleriyle çizilir. Kartın 3D görünümü yoktur.

Uygulama kendini yalnız ek bir görüntüleyici olarak tanıtır. KiCad ya da bu dosyalar
için başka bir düzenleyici kuruluysa çift tıklama dosyaları yine orada açar.

**İletişim:** [Issues](../../issues) sayfası veya furkansaribogaci@gmail.com
