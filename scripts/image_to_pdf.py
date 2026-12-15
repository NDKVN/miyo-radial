import sys
from PIL import Image


def main():
    if len(sys.argv) < 3:
        sys.stderr.write("Usage: image_to_pdf.py <input_image> <output.pdf>\n")
        sys.exit(2)

    img_path = sys.argv[1]
    pdf_path = sys.argv[2]

    with Image.open(img_path) as img:
        if img.mode in ("RGBA", "LA", "P"):
            rgba = img.convert("RGBA")
            bg = Image.new("RGB", rgba.size, (255, 255, 255))
            bg.paste(rgba, mask=rgba.split()[3])
            out = bg
        elif img.mode != "RGB":
            out = img.convert("RGB")
        else:
            out = img

        out.save(pdf_path, "PDF", resolution=100.0)


if __name__ == "__main__":
    main()
