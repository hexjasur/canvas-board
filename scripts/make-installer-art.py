"""Builds the Windows installer images from assets/logo.svg.

Output: src-tauri/icons/installer/{sidebar,header}.bmp (24-bit, the sizes NSIS expects).
The art is rendered at 4x and downscaled, so edges stay clean. Re-run after changing the logo:
    python3 scripts/make-installer-art.py
Needs rsvg-convert (librsvg) and Pillow.
"""
import subprocess, tempfile, os
from PIL import Image, ImageDraw, ImageFont

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LOGO = os.path.join(ROOT, 'assets', 'logo.svg')
OUT = os.path.join(ROOT, 'src-tauri', 'icons', 'installer')
BG = (12, 13, 16)          # matches the app's dark background
TEXT = (235, 237, 240)
MUTED = (140, 146, 156)
S = 4                      # supersampling factor

def font(size):
    for p in ['/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf',
              'C:/Windows/Fonts/segoeuib.ttf', 'C:/Windows/Fonts/arialbd.ttf']:
        if os.path.exists(p):
            return ImageFont.truetype(p, size)
    return ImageFont.load_default()

def logo(px):
    tmp = tempfile.mktemp(suffix='.png')
    subprocess.run(['rsvg-convert', '-w', str(px), '-h', str(px), LOGO, '-o', tmp], check=True)
    img = Image.open(tmp).convert('RGBA')
    os.remove(tmp)
    return img

def bmp(img, name):
    img.convert('RGB').save(os.path.join(OUT, name), 'BMP')

def sidebar():
    w, h = 164 * S, 314 * S
    im = Image.new('RGBA', (w, h), BG + (255,))
    mark = logo(150 * S)
    im.alpha_composite(mark, ((w - mark.width) // 2, 56 * S))
    d = ImageDraw.Draw(im)
    t1, t2 = 'Canvas Board', 'infinite media canvas'
    f1, f2 = font(15 * S), font(9 * S)
    d.text((w / 2, 232 * S), t1, font=f1, fill=TEXT, anchor='mm')
    d.text((w / 2, 256 * S), t2, font=f2, fill=MUTED, anchor='mm')
    bmp(im.resize((164, 314), Image.LANCZOS), 'sidebar.bmp')

def header():
    w, h = 150 * S, 57 * S
    im = Image.new('RGBA', (w, h), BG + (255,))
    mark = logo(40 * S)
    im.alpha_composite(mark, ((w - mark.width) // 2, (h - mark.height) // 2))
    bmp(im.resize((150, 57), Image.LANCZOS), 'header.bmp')

if __name__ == '__main__':
    os.makedirs(OUT, exist_ok=True)
    sidebar()
    header()
    print('wrote', OUT)
