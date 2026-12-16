"""Esempi sintetici per la valutazione OCR. Richiede ImageMagick 7."""
from pathlib import Path
import subprocess
base = Path(__file__).parent
rows = [
    "Fattura sintetica",
    "Cliente           Ginestra",
    "Codice            NUVOLA742",
    "Descrizione       Quantita     Importo",
    "Quaderno          2            12,40",
    "Matita            1             1,50",
    "Totale                         13,90",
]
args = ["magick", "-size", "1500x2100", "xc:white", "-font", "/System/Library/Fonts/Menlo.ttc", "-pointsize", "50"]
for i, row in enumerate(rows):
    args += ["-annotate", f"+100+{180+i*120}", row]

def stream(data, attrs=b""):
    return b"<< "+attrs+b" /Length %d >>\nstream\n"%len(data)+data+b"\nendstream"
def pdf(name, pages, jpg, page_attrs=None):
    images = jpg if isinstance(jpg, list) else [jpg]
    assert len(images) in (1, len(pages))
    first = 4 + len(images)
    refs = " ".join(f"{first+2*i} 0 R" for i in range(len(pages)))
    objects = [b"<< /Type /Catalog /Pages 2 0 R >>",f"<< /Type /Pages /Kids [{refs}] /Count {len(pages)} >>".encode(),
               b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
               *[stream(image,b"/Type /XObject /Subtype /Image /Width 1500 /Height 2100 /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /DCTDecode") for image in images]]
    for i, page in enumerate(pages):
        objects += [b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 840]%s /Resources << /Font << /F 3 0 R >> /XObject << /I %d 0 R >> >> /Contents %d 0 R >>"%(b" "+page_attrs[i] if page_attrs else b"", 4+i%len(images), len(objects)+2),stream(page)]
    out = b"%PDF-1.4\n"
    xref = b"0000000000 65535 f \n"
    for i, obj in enumerate(objects,1):
        xref += b"%010d 00000 n \n"%len(out)
        out += b"%d 0 obj\n"%i+obj+b"\nendobj\n"
    n = len(objects)+1
    out += b"xref\n0 %d\n"%n+xref+b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n"%(n,len(out))
    (base/name).write_bytes(out)
scan = b"q 600 0 0 840 0 0 cm /I Do Q"
if __name__ == "__main__":
    jpg = subprocess.check_output(args+["-colorspace","Gray","jpg:-"])
    pdf("scansione.pdf",[scan], jpg)
    pdf("misto.pdf",[b"BT /F 14 Tf 50 740 Td (Controllo digitale Larice) Tj ET",scan,b"",scan+b" BT /F 10 Tf 290 15 Td (4) Tj ET", b"BT /F 14 Tf 340 700 Td (23,00) Tj 1 0 0 1 40 700 Tm (Prezzo) Tj ET"], jpg)

    # Same upright scan in four shifted CropBoxes. Counter-rotate the image
    # so the visible rectangle and expected text stay constant in PDF.js.
    matrices = [b"400 0 0 560 20 85", b"0 400 -560 0 580 85",
                b"-400 0 0 -560 420 645", b"0 -400 560 0 20 485"]
    attrs = [b"/Rotate %d /CropBox [20 85 %d %d]" %
             (angle, 580 if angle % 180 else 420, 485 if angle % 180 else 645)
             for angle in (0, 90, 180, 270)]
    pdf("regioni.pdf", [b"q "+m+b" cm /I Do Q" for m in matrices], jpg, attrs)
