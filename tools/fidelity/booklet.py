"""A synthetic tender booklet for the fidelity checks: 45 upright A4 pages of Arabic and English text that can be
read out, and on the last page a text field with a value and a signed signature field.

Usage: booklet.py <directory> [fonts directory]
Writes booklet.docx (its source), plain.pdf (that source printed by LibreOffice), booklet.pdf (plain.pdf with
its two fields, the signature signed by a key made here) and fields.json (where the fields stand, in points
from the top left corner of their page). Needs LibreOffice, Poppler, and `uv run --with pikepdf --with pyhanko`.
"""
import io, json, os, random, re, subprocess, sys, tempfile, zipfile
from pathlib import Path
from xml.sax.saxutils import escape

PAGES = 45
FONT = 'Amiri'
W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"'
REL = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'

ARABIC = [
    'يلتزم المتعاقد بتنفيذ الأعمال الموضحة في هذه الكراسة وفقاً للمواصفات الفنية المعتمدة',
    'تُقدَّم العروض في مظروف مختوم يحمل اسم المنافسة ورقمها وتاريخ تقديمها',
    'لا يجوز للمتعاقد التنازل عن العقد أو أي جزء منه للغير إلا بموافقة كتابية من الجهة',
    'تكون مدة العقد اثني عشر شهراً تبدأ من تاريخ استلام الموقع بموجب محضر رسمي',
    'يُصرف المستخلص الشهري بعد اعتماده من المشرف على التنفيذ خلال ثلاثين يوماً',
    'تُطبَّق غرامة تأخير لا تتجاوز عشرة بالمئة من القيمة الإجمالية للعقد',
    'يحق للجهة زيادة الأعمال أو تخفيضها بنسبة لا تتجاوز عشرة بالمئة من قيمة العقد',
    'يقدم المتعاقد ضماناً نهائياً بنسبة خمسة بالمئة من قيمة العقد ساري المفعول طوال مدته',
    'تخضع جميع المواد الموردة للفحص والاختبار قبل استخدامها في الموقع',
    'يلتزم المتعاقد بتوفير العمالة المؤهلة والمعدات اللازمة لتنفيذ الأعمال في مواعيدها',
    'تُحل النزاعات الناشئة عن هذا العقد ودياً فإن تعذر ذلك فتُحال إلى المحكمة المختصة',
    'يجب أن تكون الأسعار شاملة لضريبة القيمة المضافة وجميع الرسوم الأخرى',
    'تلتزم الجهة بتسليم الموقع خالياً من العوائق خلال أسبوعين من توقيع العقد',
    'يُعد هذا الملحق جزءاً لا يتجزأ من العقد ويُقرأ ويُفسَّر معه',
    'على المتعاقد الالتزام بأنظمة السلامة والصحة المهنية المعمول بها في المملكة',
]
NUMBERS = ['بمبلغ 12,500 ريال', 'وفق المعيار ISO 9001', 'اعتباراً من 2026-03-01', 'خلال 30 يوماً', 'لدى البنك SNB', 'بنسبة 15%']
ENGLISH = [
    'The Contractor shall perform the works described in this booklet in accordance with the approved specifications',
    'Bids shall be submitted in a sealed envelope bearing the tender name, number and date of submission',
    'The contract term is twelve months starting from the date the site is handed over',
    'Monthly invoices are paid within thirty days after approval by the supervising engineer',
    'A delay penalty not exceeding ten percent of the total contract value shall apply',
    'All supplied materials are subject to inspection and testing before use on site',
    'Disputes arising from this contract shall be settled amicably, failing which by the competent court',
]
CHAPTERS = [
    ('الباب الأول: مقدمة', 'Chapter 1: Introduction'),
    ('الباب الثاني: الأحكام العامة', 'Chapter 2: General provisions'),
    ('الباب الثالث: إعداد العروض', 'Chapter 3: Preparing bids'),
    ('الباب الرابع: تقييم العروض', 'Chapter 4: Evaluating bids'),
    ('الباب الخامس: التعاقد', 'Chapter 5: Contracting'),
    ('الباب السادس: الضمانات', 'Chapter 6: Guarantees'),
    ('الباب السابع: نطاق العمل', 'Chapter 7: Scope of work'),
    ('الباب الثامن: المواصفات الفنية', 'Chapter 8: Technical specifications'),
]


def run(text, rtl, size=26):
    rtl_mark = '<w:rtl/>' if rtl else ''
    return (f'<w:r><w:rPr><w:rFonts w:ascii="{FONT}" w:hAnsi="{FONT}" w:cs="{FONT}"/>{rtl_mark}<w:sz w:val="{size}"/><w:szCs w:val="{size}"/></w:rPr>'
            f'<w:t xml:space="preserve">{escape(text)}</w:t></w:r>')


def para(text, rtl=True, size=26, jc=None, after=120, extra=''):
    jc = jc or ('both' if len(text) > 60 else 'start')
    # Word says the start of either kind of paragraph as `left`: a right-to-left one stands at the right.
    jc = 'left' if jc == 'start' else jc
    bidi = '<w:bidi/>' if rtl else '<w:bidi w:val="0"/>'
    return f'<w:p><w:pPr>{bidi}{extra}<w:spacing w:after="{after}" w:line="300" w:lineRule="auto"/><w:jc w:val="{jc}"/></w:pPr>{run(text, rtl, size)}</w:p>'


BREAK = '<w:p><w:r><w:br w:type="page"/></w:r></w:p>'


def table(rows):
    cell = lambda text: (f'<w:tc><w:tcPr><w:tcW w:w="3005" w:type="dxa"/></w:tcPr>{para(text, after=0, jc="center")}</w:tc>')
    lines = ''.join(f'<w:tr>{"".join(cell(text) for text in row)}</w:tr>' for row in rows)
    border = ''.join(f'<w:{side} w:val="single" w:sz="4" w:space="0" w:color="000000"/>' for side in ('top', 'left', 'bottom', 'right', 'insideH', 'insideV'))
    return (f'<w:tbl><w:tblPr><w:bidiVisual/><w:tblW w:w="9015" w:type="dxa"/><w:tblBorders>{border}</w:tblBorders></w:tblPr>'
            f'<w:tblGrid>{"<w:gridCol w:w=\"3005\"/>" * 3}</w:tblGrid>{lines}</w:tbl>')


def clause(rng, chapter, number):
    words = rng.sample(ARABIC, rng.randint(2, 4))
    if rng.random() < 0.5:
        words.insert(rng.randint(0, len(words)), rng.choice(NUMBERS))
    return f'البند {chapter}.{number}: ' + '، '.join(words) + '.'


def body(paragraphs):
    """The booklet's text: a cover, eight chapters each from a new page, and the signing page."""
    rng = random.Random(45)
    out = [para('كراسة الشروط والمواصفات', size=48, jc='center', after=400),
           para('Terms and Specifications Booklet', rtl=False, size=40, jc='center', after=400),
           para('المنافسة رقم 2026/45 — Tender No. 2026/45', size=28, jc='center'), BREAK]
    for at, (arabic, english) in enumerate(CHAPTERS, 1):
        out.append(para(arabic, size=36, jc='start', after=200, extra='<w:keepNext/>'))
        out.append(para(english, rtl=False, size=30, jc='start', after=200, extra='<w:keepNext/>'))
        for number in range(1, paragraphs + 1):
            out.append(para(clause(rng, at, number)))
            if number % 6 == 0:
                out.append(para(' '.join(rng.sample(ENGLISH, 2)) + '.', rtl=False))
        if at == 3:
            out.append(table([['البند', 'الكمية', 'السعر'], *[[f'صنف {n}', str(n * 12), f'{n * 1250:,} SAR'] for n in range(1, 9)]]))
        out.append(BREAK)
    out += [para('صفحة التوقيع — Signing page', size=36, jc='center', after=400),
            para('يقر المتعاقد بأنه اطلع على جميع شروط هذه الكراسة ومواصفاتها وقبلها.', after=600),
            para('اسم المتعاقد:', jc='start', after=900), para('التوقيع:', jc='start', after=900),
            para('Date: 2026-03-01', rtl=False, jc='start')]
    return ''.join(out)


def docx(paragraphs):
    foot = (f'<w:ftr {W}><w:p><w:pPr><w:jc w:val="center"/></w:pPr>{run("صفحة ", True, 20)}'
            f'<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>{run("1", True, 20)}<w:r><w:fldChar w:fldCharType="end"/></w:r></w:p></w:ftr>')
    section = ('<w:sectPr><w:footerReference w:type="default" r:id="rIdF"/><w:pgSz w:w="11906" w:h="16838"/>'
               '<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/><w:bidi/></w:sectPr>')
    styles = (f'<w:styles {W}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="{FONT}" w:hAnsi="{FONT}" w:cs="{FONT}"/><w:sz w:val="26"/><w:szCs w:val="26"/></w:rPr></w:rPrDefault></w:docDefaults>'
              '<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style></w:styles>')
    files = {
        '[Content_Types].xml': '<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
        '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>'
        '<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>'
        '<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>'
        '<Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/></Types>',
        '_rels/.rels': f'<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="word/document.xml"/></Relationships>',
        'word/_rels/document.xml.rels': f'<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdS" Type="{REL}/styles" Target="styles.xml"/><Relationship Id="rIdF" Type="{REL}/footer" Target="footer1.xml"/></Relationships>',
        'word/document.xml': f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {W}><w:body>{body(paragraphs)}{section}</w:body></w:document>',
        'word/styles.xml': f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?>{styles}',
        'word/footer1.xml': f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?>{foot}',
    }
    out = io.BytesIO()
    with zipfile.ZipFile(out, 'w', zipfile.ZIP_DEFLATED) as made:
        for name, text in files.items():
            made.writestr(name, text)
    return out.getvalue()


def fallbacks(fonts, used=()):
    """The editor's stand-ins and fallbacks (`stand-ins.txt`, `fallbacks.txt` beside the fonts) told to fontconfig, so that
    a font neither has (of those `used`) is replaced by the same one on both sides."""
    family = lambda stem: next((subprocess.run(['fc-scan', '--format', '%{family[0]}\n', str(path)], capture_output=True, text=True).stdout.split('\n')[0]
                                for path in Path(fonts).glob(f'{stem}.*') if path.suffix.lower() in ('.ttf', '.otf')), stem)
    known = {subprocess.run(['fc-scan', '--format', '%{family[0]}\n', str(path)], capture_output=True, text=True).stdout.split('\n')[0].lower()
             for path in Path(fonts).iterdir() if path.suffix.lower() in ('.ttf', '.otf')}
    said = ''
    stand_ins = Path(fonts) / 'stand-ins.txt'
    for line in stand_ins.read_text().splitlines() if stand_ins.exists() else []:
        if '=' in line:
            name, stem = (part.strip() for part in line.split('=', 1))
            said += f'<alias binding="same"><family>{escape(name)}</family><prefer><family>{escape(family(stem))}</family></prefer></alias>'
    named = {line.split('=', 1)[0].strip().lower() for line in stand_ins.read_text().splitlines() if '='in line} if stand_ins.exists() else set()
    listed = Path(fonts) / 'fallbacks.txt'
    # Without a list the editor falls back to the directory's fonts in the order of their file names.
    stems = listed.read_text().split() if listed.exists() else [path.stem for path in sorted(Path(fonts).iterdir()) if path.suffix.lower() in ('.ttf', '.otf')]
    prefer = ''.join(f'<family>{escape(family(stem.strip()))}</family>' for stem in stems if stem.strip())
    for name in sorted({name for name in used if name.lower() not in known | named}):
        said += f'<alias binding="strong"><family>{escape(name)}</family><prefer>{prefer}</prefer></alias>'
    return said


def office_pdf(docx_path, out_pdf, fonts):
    """A Word file printed by LibreOffice, with only `fonts` added to what it sees, in a profile of its own."""
    with tempfile.TemporaryDirectory(dir=Path(out_pdf).parent) as tmp:
        config = Path(tmp) / 'fonts.conf'
        with zipfile.ZipFile(docx_path) as packed:
            xml = ''.join(packed.read(name).decode('utf-8', 'replace') for name in packed.namelist() if name.endswith('.xml'))
        used = set(re.findall(r'w:(?:ascii|hAnsi|cs|eastAsia)="([^"]+)"', xml))
        config.write_text(f'<fontconfig><include>/etc/fonts/fonts.conf</include><dir>{escape(str(Path(fonts).resolve()))}</dir><cachedir>{escape(tmp)}</cachedir>{fallbacks(fonts, used)}</fontconfig>')
        subprocess.run(['soffice', f'-env:UserInstallation={Path(tmp).as_uri()}/profile', '--headless', '--convert-to', 'pdf:writer_pdf_Export',
                        '--outdir', tmp, str(docx_path)], check=True, timeout=300, capture_output=True, env={**os.environ, 'FONTCONFIG_FILE': str(config)})
        Path(tmp, Path(docx_path).with_suffix('.pdf').name).rename(out_pdf)


def pages_of(pdf):
    return int(subprocess.run(['qpdf', '--show-npages', str(pdf)], capture_output=True, text=True, check=True).stdout)


def label_box(pdf, page, word):
    """The box of the label `word:` on a page, in points from the page's top left."""
    import re
    xml = subprocess.run(['pdftotext', '-bbox', '-f', str(page), '-l', str(page), str(pdf), '-'], capture_output=True, text=True, check=True).stdout
    for x0, y0, x1, y1, said in re.findall(r'<word xMin="([\d.]+)" yMin="([\d.]+)" xMax="([\d.]+)" yMax="([\d.]+)">([^<]*)</word>', xml):
        # Poppler gives a right-to-left word's letters as they stand on the page.
        if ':' in said and said.strip().strip(':') in (word, word[::-1]):
            return float(x0), float(y0), float(x1), float(y1)
    raise SystemExit(f'no word {word!r} on page {page}')


def with_fields(plain, out, fields_json):
    """The text field and the signed signature field put on the last page, beside their labels."""
    import pikepdf
    from cryptography import x509
    from cryptography.hazmat.primitives import hashes, serialization
    from cryptography.hazmat.primitives.asymmetric import rsa
    from cryptography.x509.oid import NameOID
    import datetime
    from pyhanko.sign import signers, fields as sigfields
    from pyhanko.pdf_utils.incremental_writer import IncrementalPdfFileWriter

    last = pages_of(plain)
    pdf = pikepdf.open(plain)
    height = float(pdf.pages[-1].mediabox[3])
    name_box = label_box(plain, last, 'المتعاقد')
    sign_box = label_box(plain, last, 'التوقيع')
    # Each field stands left of its label, on its line, 200 points wide; the signature is taller.
    text_rect = (name_box[0] - 230, name_box[1] - 4, name_box[0] - 30, name_box[3] + 4)
    sign_rect = (sign_box[0] - 230, sign_box[1] - 30, sign_box[0] - 30, sign_box[3] + 10)
    flip = lambda r: [r[0], height - r[3], r[2], height - r[1]]
    page = pdf.pages[-1]
    widget = pdf.make_indirect(pikepdf.Dictionary(
        Type=pikepdf.Name.Annot, Subtype=pikepdf.Name.Widget, FT=pikepdf.Name.Tx, T=pikepdf.String('contractor_name'),
        V=pikepdf.String('Al-Amal Contracting 7001'), Rect=flip(text_rect), F=4, P=page.obj, DA=pikepdf.String('/Helv 12 Tf 0 g')))
    page.obj.Annots = pdf.make_indirect(pikepdf.Array([widget]))
    pdf.Root.AcroForm = pdf.make_indirect(pikepdf.Dictionary(Fields=pikepdf.Array([widget]), NeedAppearances=True))
    staged = Path(out).with_suffix('.staged.pdf')
    pdf.save(staged)
    with tempfile.TemporaryDirectory() as tmp:
        key = rsa.generate_private_key(public_exponent=65537, key_size=2048)
        who = x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, 'Synthetic Signer')])
        now = datetime.datetime(2026, 1, 1, tzinfo=datetime.timezone.utc)
        cert = (x509.CertificateBuilder().subject_name(who).issuer_name(who).public_key(key.public_key()).serial_number(45)
                .not_valid_before(now).not_valid_after(now + datetime.timedelta(days=3650)).sign(key, hashes.SHA256()))
        Path(tmp, 'key.pem').write_bytes(key.private_bytes(serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8, serialization.NoEncryption()))
        Path(tmp, 'cert.pem').write_bytes(cert.public_bytes(serialization.Encoding.PEM))
        signer = signers.SimpleSigner.load(str(Path(tmp, 'key.pem')), str(Path(tmp, 'cert.pem')))
        with open(staged, 'rb') as source, open(out, 'wb') as target:
            writer = IncrementalPdfFileWriter(source)
            spec = sigfields.SigFieldSpec(sig_field_name='contractor_signature', on_page=last - 1, box=tuple(flip(sign_rect)))
            signers.sign_pdf(writer, signers.PdfSignatureMetadata(field_name='contractor_signature'), signer=signer, new_field_spec=spec, output=target)
    staged.unlink()
    places = [{'name': 'contractor_name', 'kind': 'text', 'page': last, 'rect': list(text_rect)},
              {'name': 'contractor_signature', 'kind': 'signature', 'page': last, 'rect': list(sign_rect)}]
    Path(fields_json).write_text(json.dumps({'pages': [[595.3, 841.9]] * last, 'fields': places}, indent=1))


def build(out, fonts):
    out = Path(out)
    out.mkdir(parents=True, exist_ok=True)
    # As many clauses a chapter as make the booklet 45 pages as LibreOffice prints it.
    paragraphs, tried = 40, {}
    while paragraphs not in tried:
        (out / 'booklet.docx').write_bytes(docx(paragraphs))
        office_pdf(out / 'booklet.docx', out / 'plain.pdf', fonts)
        tried[paragraphs] = count = pages_of(out / 'plain.pdf')
        if count == PAGES:
            break
        paragraphs += 1 if count < PAGES else -1
    if count != PAGES:
        raise SystemExit(f'the booklet is {count} pages, not {PAGES}: {tried}')
    with_fields(out / 'plain.pdf', out / 'booklet.pdf', out / 'fields.json')
    return out


if __name__ == '__main__':
    root = __file__.rsplit('/tools/', 1)[0]
    build(sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else f'{root}/fixtures/fonts')
    print('booklet written to', sys.argv[1])
