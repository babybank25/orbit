from PIL import Image, ImageDraw

# Create 32x32 RGBA image with 100% transparent background
img = Image.new("RGBA", (32, 32), (0, 0, 0, 0))
draw = ImageDraw.Draw(img)

# Center is (15.5, 15.5)
# Draw outer high-contrast white ring (radius 13)
# Bounding box [2, 2, 29, 29]
draw.ellipse([2, 2, 29, 29], outline=(255, 255, 255, 255), width=2)

# Draw inner lavender radial orbit circle (radius 7)
# Bounding box [8, 8, 23, 23]
draw.ellipse([8, 8, 23, 23], outline=(192, 132, 252, 255), width=2)

# Draw bright center core dot (radius 3)
# Bounding box [13, 13, 18, 18]
draw.ellipse([13, 13, 18, 18], fill=(255, 255, 255, 255))

# 4 directional satellite markers at N, S, E, W
draw.point([(15, 4), (16, 4)], fill=(192, 132, 252, 255))
draw.point([(15, 27), (16, 27)], fill=(192, 132, 252, 255))
draw.point([(4, 15), (4, 16)], fill=(192, 132, 252, 255))
draw.point([(27, 15), (27, 16)], fill=(192, 132, 252, 255))

# Enforce strict binary alpha: exactly 0 or 255 (no intermediate anti-aliasing alpha)
pixels = img.load()
for y in range(32):
    for x in range(32):
        r, g, b, a = pixels[x, y]
        if a > 40:
            pixels[x, y] = (r, g, b, 255)
        else:
            pixels[x, y] = (0, 0, 0, 0)

img.save("src-tauri/icons/tray-icon.png", format="PNG")
print("Saved high-contrast binary-alpha src-tauri/icons/tray-icon.png")
