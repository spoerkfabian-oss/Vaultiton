"""Draws the program icon: an archive with one drawer per program of the suite.

Needs Pillow. Run from the repository root after a change here.
"""

from PIL import Image, ImageDraw

SIZE = 1024
DRAWERS = [(245, 160, 90), (190, 140, 250), (110, 210, 150), (110, 180, 250)]
FOLDER = "crates/vault-app/assets/"

image = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
draw = ImageDraw.Draw(image)
draw.rounded_rectangle((40, 40, SIZE - 40, SIZE - 40), radius=210, fill=(27, 29, 37, 255))
for index, colour in enumerate(DRAWERS):
    top = 188 + index * 168
    draw.rounded_rectangle((200, top, SIZE - 200, top + 140), radius=36, fill=colour + (255,))
    draw.rounded_rectangle((412, top + 52, SIZE - 412, top + 88), radius=18, fill=(27, 29, 37, 255))
image.resize((256, 256), Image.LANCZOS).save(FOLDER + "icon-256.png", optimize=True)
image.save(FOLDER + "icon.ico", sizes=[(s, s) for s in (16, 24, 32, 48, 64, 128, 256)])
