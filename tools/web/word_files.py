"""Word files written here as Word writes them, for the reader's checks: a table of contents three ways, a letterhead behind the text, a watermark and a page background."""

import io, struct, sys, zipfile, zlib

NS = ('xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" '
      'xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" '
      'xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" '
      'xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" '
      'xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" '
      'xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" '
      'xmlns:w10="urn:schemas-microsoft-com:office:word"')
REL = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'
EMU = 635


def png(width, height, paint):
    """A PNG of `paint(x, y)` -> (r, g, b)."""
    rows = b''.join(b'\0' + b''.join(bytes(paint(x, y)) for x in range(width)) for y in range(height))
    chunk = lambda kind, data: struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data) & 0xFFFFFFFF)
    return b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', width, height, 8, 2, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(rows, 9)) + chunk(b'IEND', b'')


def letterhead_png():
    """A sheet's letterhead, 60 by 85: a dark green band at the top, a gold line under it and a band at the foot."""
    return png(60, 85, lambda x, y: (20, 90, 60) if y < 8 else (200, 160, 40) if y < 9 else (20, 90, 60) if y >= 80 else (255, 255, 255))


def band_png():
    return png(84, 4, lambda x, y: (200, 160, 40) if y == 0 else (20, 90, 60))


def mark_png():
    return png(40, 40, lambda x, y: (190, 30, 30) if abs(x - y) < 3 or abs(x + y - 39) < 3 else (255, 255, 255))


def paper_png():
    return png(70, 99, lambda x, y: (250, 244, 225) if (x + y) % 4 else (240, 230, 200))


def pack(document, parts=(), rels=(), media=(), settings='', styles=''):
    """A Word file: `parts` are (name, kind, xml, own rels) for heads and feet; `rels` are the document's relations."""
    types = ['<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>',
             '<Default Extension="xml" ContentType="application/xml"/>', '<Default Extension="png" ContentType="image/png"/>',
             '<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>',
             '<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>',
             '<Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/>']
    relations = [f'<Relationship Id="rIdS" Type="{REL}/styles" Target="styles.xml"/>', f'<Relationship Id="rIdT" Type="{REL}/settings" Target="settings.xml"/>', *rels]
    files = {}
    for name, kind, xml, own in parts:
        types.append(f'<Override PartName="/word/{name}" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.{kind}+xml"/>')
        files[f'word/{name}'] = xml
        if own:
            files[f'word/_rels/{name}.rels'] = f'<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{"".join(own)}</Relationships>'
    files['[Content_Types].xml'] = f'<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">{"".join(types)}</Types>'
    files['_rels/.rels'] = f'<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="word/document.xml"/></Relationships>'
    files['word/_rels/document.xml.rels'] = f'<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{"".join(relations)}</Relationships>'
    files['word/document.xml'] = f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {NS}>{document}</w:document>'
    files['word/settings.xml'] = f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings {NS}>{settings}</w:settings>'
    files['word/styles.xml'] = f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles {NS}>{STYLES}{styles}</w:styles>'
    out = io.BytesIO()
    with zipfile.ZipFile(out, 'w', zipfile.ZIP_DEFLATED) as made:
        for name, text in files.items():
            made.writestr(name, text)
        for name, data in media:
            made.writestr(f'word/media/{name}', data)
    return out.getvalue()


STYLES = (
    '<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Times New Roman" w:cs="Times New Roman"/><w:sz w:val="24"/></w:rPr></w:rPrDefault></w:docDefaults>'
    '<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>'
    '<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:pPr><w:keepNext/><w:spacing w:before="240" w:after="120"/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:sz w:val="32"/></w:rPr></w:style>'
    '<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:pPr><w:keepNext/><w:spacing w:before="200" w:after="80"/><w:outlineLvl w:val="1"/></w:pPr><w:rPr><w:b/><w:sz w:val="28"/></w:rPr></w:style>'
    '<w:style w:type="paragraph" w:styleId="TOCHeading"><w:name w:val="TOC Heading"/><w:basedOn w:val="Heading1"/><w:next w:val="Normal"/><w:pPr><w:outlineLvl w:val="9"/></w:pPr></w:style>'
    '<w:style w:type="paragraph" w:styleId="TOC1"><w:name w:val="toc 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:pPr><w:spacing w:after="100"/></w:pPr></w:style>'
    '<w:style w:type="paragraph" w:styleId="TOC2"><w:name w:val="toc 2"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:pPr><w:spacing w:after="100"/><w:ind w:left="240"/></w:pPr></w:style>'
    '<w:style w:type="character" w:styleId="Hyperlink"><w:name w:val="Hyperlink"/><w:rPr><w:color w:val="0563C1"/><w:u w:val="single"/></w:rPr></w:style>'
)


def run(text, rtl=False):
    return f'<w:r>{"<w:rPr><w:rtl/></w:rPr>" if rtl else ""}<w:t xml:space="preserve">{text}</w:t></w:r>'


def para(text, style=None, rtl=False, extra=''):
    props = (f'<w:pStyle w:val="{style}"/>' if style else '') + ('<w:bidi/>' if rtl else '') + extra
    return f'<w:p>{f"<w:pPr>{props}</w:pPr>" if props else ""}{run(text, rtl) if text else ""}</w:p>'


BREAK = '<w:p><w:r><w:br w:type="page"/></w:r></w:p>'


def section(rtl, inner=''):
    return f'<w:sectPr>{inner}<w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/>{"<w:bidi/>" if rtl else ""}</w:sectPr>'


def titles(rtl):
    """The titles a table of contents lists, by level, with the bookmark each has and the page Word last found it on: stale, as after an edit Word was not told of."""
    if rtl:
        return [(1, 'المادة الأولى: التعريفات', '_Toc100', 5), (2, 'تعريف الطرفين', '_Toc101', 5), (1, 'المادة الثانية: الالتزامات', '_Toc102', 7), (2, 'التزامات الطرف الأول', '_Toc103', 7)]
    return [(1, 'Definitions', '_Toc200', 5), (2, 'The parties', '_Toc201', 5), (1, 'Obligations', '_Toc202', 7), (2, 'Duties of the first party', '_Toc203', 7)]


def entry(level, text, anchor, page, rtl, opens='', closes=''):
    """One line of Word's contents: a link to the title's bookmark, dots to a tab at the right margin, and the title's page by PAGEREF."""
    tabs = '<w:tabs><w:tab w:val="right" w:leader="dot" w:pos="9016"/></w:tabs>'
    hidden = '<w:rPr><w:webHidden/></w:rPr>'
    ref = (f'<w:r>{hidden}<w:tab/></w:r><w:r>{hidden}<w:fldChar w:fldCharType="begin"/></w:r><w:r>{hidden}<w:instrText xml:space="preserve"> PAGEREF {anchor} \\h </w:instrText></w:r>'
           f'<w:r>{hidden}</w:r><w:r>{hidden}<w:fldChar w:fldCharType="separate"/></w:r><w:r>{hidden}<w:t>{page}</w:t></w:r><w:r>{hidden}<w:fldChar w:fldCharType="end"/></w:r>')
    link = f'<w:hyperlink w:anchor="{anchor}" w:history="1"><w:r><w:rPr><w:rStyle w:val="Hyperlink"/>{"<w:rtl/>" if rtl else ""}</w:rPr><w:t>{text}</w:t></w:r>{ref}</w:hyperlink>'
    return f'<w:p><w:pPr><w:pStyle w:val="TOC{level}"/>{"<w:bidi/>" if rtl else ""}{tabs}<w:rPr><w:noProof/></w:rPr></w:pPr>{opens}{link}{closes}</w:p>'


def body_text(rtl, sdt=True, simple=False):
    """A title, the contents, and the titles they list on the pages after."""
    found = titles(rtl)
    heading = 'الفهرس' if rtl else 'Contents'
    begin = '<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> TOC \\o "1-3" \\h \\z \\u </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>'
    end = '<w:r><w:fldChar w:fldCharType="end"/></w:r>'
    if simple:
        listed = f'<w:p><w:pPr>{"<w:bidi/>" if rtl else ""}</w:pPr><w:fldSimple w:instr=" TOC \\o &quot;1-2&quot; \\h \\z \\u "><w:r><w:t>Right-click to update the table of contents.</w:t></w:r></w:fldSimple></w:p>'
    else:
        lines = [entry(level, text, anchor, page, rtl, begin if at == 0 else '', end if at == len(found) - 1 else '') for at, (level, text, anchor, page) in enumerate(found)]
        listed = ''.join(lines)
    toc = para(heading, 'TOCHeading', rtl) + listed
    if sdt:
        toc = f'<w:sdt><w:sdtPr><w:id w:val="-1"/><w:docPartObj><w:docPartGallery w:val="Table of Contents"/><w:docPartUnique/></w:docPartObj></w:sdtPr><w:sdtContent>{toc}</w:sdtContent></w:sdt>'
    title = 'عقد تقديم خدمات' if rtl else 'Services agreement'
    words = ('يلتزم الطرفان بما ورد في هذا العقد من أحكام وشروط. ' if rtl else 'The parties agree to the terms set out in this agreement. ') * 6
    pages = [para(title, None, rtl, '<w:jc w:val="center"/>'), toc, BREAK]
    for at, (level, text, anchor, _) in enumerate(found):
        mark = f'<w:bookmarkStart w:id="{at}" w:name="{anchor}"/>'
        pages.append(f'<w:p><w:pPr><w:pStyle w:val="Heading{level}"/>{"<w:bidi/>" if rtl else ""}</w:pPr>{mark}{run(text, rtl)}<w:bookmarkEnd w:id="{at}"/></w:p>')
        pages.append(para(words, None, rtl))
        if at == 1:
            pages.append(BREAK)
    return ''.join(pages)


def contents(kind):
    """`sdt` (Arabic, in a block Word marks as contents), `bare` (English, the field alone) or `simple` (a TOC field Word was never asked to fill)."""
    rtl = kind == 'sdt'
    body = body_text(rtl, sdt=kind == 'sdt', simple=kind == 'simple')
    return pack(f'<w:body>{body}{section(rtl)}</w:body>')


def anchored(rid, x, y, width, height, behind=True, name='Letterhead', relative='page', across=None):
    """A picture anchored to the page, with no text round it, behind the text or in front of it: lengths in twips."""
    graphic = (f'<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="0" name="{name}.png"/><pic:cNvPicPr/></pic:nvPicPr>'
               f'<pic:blipFill><a:blip r:embed="{rid}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{width * EMU}" cy="{height * EMU}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic>')
    return (f'<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="251658240" behindDoc="{1 if behind else 0}" locked="0" layoutInCell="1" allowOverlap="1">'
            f'<wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="{across or relative}"><wp:posOffset>{x * EMU}</wp:posOffset></wp:positionH><wp:positionV relativeFrom="{relative}"><wp:posOffset>{y * EMU}</wp:posOffset></wp:positionV>'
            f'<wp:extent cx="{width * EMU}" cy="{height * EMU}"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapNone/><wp:docPr id="1" name="{name}" descr="{name}"/><wp:cNvGraphicFramePr/>{graphic}</wp:anchor></w:drawing></w:r>')


def head(inner):
    return f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:hdr {NS}>{inner}</w:hdr>'


def foot(inner):
    return f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:ftr {NS}>{inner}</w:ftr>'


def image_rel(rid, name):
    return f'<Relationship Id="{rid}" Type="{REL}/image" Target="media/{name}"/>'


def letterhead(down=None):
    """Arabic, three pages: the first page's head holds a letterhead the size of the sheet behind the text; every other page has a line of words at its head; every page's foot a band at the bottom of the sheet behind its text.
    With `down`, the band is counted from its paragraph that many twips down and from the margin across, as Google Docs writes it."""
    first = head(f'<w:p><w:pPr><w:pStyle w:val="Header"/><w:bidi/></w:pPr>{anchored("rIdL", 0, 0, 11906, 16838)}</w:p>')
    every = head('<w:p><w:pPr><w:bidi/><w:jc w:val="center"/></w:pPr>' + run('شركة المثال للخدمات', True) + '</w:p>')
    band = anchored('rIdB', 0, 16838 - 567, 11906, 567, name='Band') if down is None else anchored('rIdB', -1440, down, 11906, 567, name='Band', relative='paragraph', across='margin')
    bottom = foot(f'<w:p><w:pPr><w:bidi/></w:pPr>{band}</w:p>')
    parts = [('header1.xml', 'header', every, []), ('header2.xml', 'header', first, [image_rel('rIdL', 'letterhead.png')]), ('footer1.xml', 'footer', bottom, [image_rel('rIdB', 'band.png')])]
    rels = [f'<Relationship Id="rIdH1" Type="{REL}/header" Target="header1.xml"/>', f'<Relationship Id="rIdH2" Type="{REL}/header" Target="header2.xml"/>', f'<Relationship Id="rIdF1" Type="{REL}/footer" Target="footer1.xml"/>']
    refs = '<w:headerReference w:type="default" r:id="rIdH1"/><w:headerReference w:type="first" r:id="rIdH2"/><w:footerReference w:type="default" r:id="rIdF1"/><w:footerReference w:type="first" r:id="rIdF1"/>'
    words = 'يلتزم الطرفان بما ورد في هذا العقد من أحكام وشروط. ' * 8
    body = para('عقد تقديم خدمات', 'Heading1', True, '<w:jc w:val="center"/>') + ''.join(para(words, None, True) + (BREAK if at in (1, 3) else '') for at in range(5))
    return pack(f'<w:body>{body}{section(True, refs + "<w:titlePg/>")}</w:body>', parts, rels, [('letterhead.png', letterhead_png()), ('band.png', band_png())])


def table_sides(rtl):
    """A page read from the right or the left with two tables: the first says it starts at the other side, as Google Docs and Word write it; the second says nothing."""
    cells = lambda words: '<w:tr>' + ''.join(f'<w:tc><w:tcPr><w:tcW w:w="4500" w:type="dxa"/></w:tcPr>{para(word, None, rtl)}</w:tc>' for word in words) + '</w:tr>'
    grid = '<w:tblGrid><w:gridCol w:w="4500"/><w:gridCol w:w="4500"/></w:tblGrid>'
    said = f'<w:tbl><w:tblPr><w:bidiVisual w:val="{0 if rtl else 1}"/><w:tblW w:w="9000" w:type="dxa"/></w:tblPr>{grid}{cells(["one", "two"])}</w:tbl>'
    plain = f'<w:tbl><w:tblPr><w:tblW w:w="9000" w:type="dxa"/></w:tblPr>{grid}{cells(["three", "four"])}</w:tbl>'
    return pack(f'<w:body>{para("Tables", None, rtl)}{said}{para("", None, rtl)}{plain}{para("", None, rtl)}{section(rtl)}</w:body>')


def watermark():
    """English, two pages, a picture washed out behind the text of every page, in the middle of the margins: a VML shape in the head, as Word writes its watermarks."""
    shape = ('<w:r><w:pict><v:shapetype id="_x0000_t75" coordsize="21600,21600" o:spt="75" o:preferrelative="t" path="m@4@5l@4@11@9@11@9@5xe" filled="f" stroked="f"/>'
             '<v:shape id="WordPictureWatermark1" o:spid="_x0000_s2049" type="#_x0000_t75" style="position:absolute;margin-left:0;margin-top:0;width:300pt;height:300pt;z-index:-251657216;'
             'mso-position-horizontal:center;mso-position-horizontal-relative:margin;mso-position-vertical:center;mso-position-vertical-relative:margin" o:allowincell="f">'
             '<v:imagedata r:id="rIdW" o:title="mark" gain="19661f" blacklevel="22938f"/></v:shape></w:pict></w:r>')
    inner = head(f'<w:p><w:pPr><w:pStyle w:val="Header"/></w:pPr>{shape}</w:p>')
    parts = [('header1.xml', 'header', inner, [image_rel('rIdW', 'mark.png')])]
    rels = [f'<Relationship Id="rIdH1" Type="{REL}/header" Target="header1.xml"/>']
    words = 'The parties agree to the terms set out in this agreement. ' * 8
    body = para('Draft agreement', 'Heading1') + ''.join(para(words) + (BREAK if at == 2 else '') for at in range(5))
    return pack(f'<w:body>{body}{section(False, "<w:headerReference w:type=\"default\" r:id=\"rIdH1\"/>")}</w:body>', parts, rels, [('mark.png', mark_png())])


def background():
    """English, one page coloured as Word colours a page, and a picture filling it, shown as Word shows it."""
    ground = '<w:background w:color="FFF2CC"><v:background id="_x0000_s1025" o:bwmode="white" fillcolor="#fff2cc" o:targetscreensize="1024,768"><v:fill r:id="rIdP" o:title="paper" recolor="t" type="frame"/></v:background></w:background>'
    words = 'The parties agree to the terms set out in this agreement. ' * 8
    body = para('Agreement on paper', 'Heading1') + para(words)
    rels = [image_rel('rIdP', 'paper.png')]
    return pack(f'{ground}<w:body>{body}{section(False)}</w:body>', (), rels, [('paper.png', paper_png())], settings='<w:displayBackgroundShape/>')


def colour():
    """English, a page colour alone."""
    words = 'The parties agree to the terms set out in this agreement. ' * 8
    return pack(f'<w:background w:color="DDEBF7"/><w:body>{para("Coloured page", "Heading1")}{para(words)}{section(False)}</w:body>')


def sections():
    """English, three sections and even pages with heads of their own: the second section its own head, the third a cover's head on its first page and no foot there."""
    line = lambda text: head(f'<w:p>{run(text)}</w:p>')
    parts = [('header1.xml', 'header', line('Head one'), []), ('header2.xml', 'header', line('Head even'), []), ('header3.xml', 'header', line('Head two'), []),
             ('header4.xml', 'header', line('Cover three'), []), ('footer1.xml', 'footer', foot(f'<w:p>{run("Foot one")}</w:p>'), [])]
    rels = [f'<Relationship Id="rId{n}" Type="{REL}/{kind}" Target="{name}"/>' for n, (name, kind, _, _) in enumerate(parts)]
    refs = lambda *said: ''.join(f'<w:{kind}Reference w:type="{type}" r:id="rId{n}"/>' for kind, type, n in said)
    first = refs(('header', 'default', 0), ('header', 'even', 1), ('footer', 'default', 4))
    second = refs(('header', 'default', 2))
    third = refs(('header', 'first', 3), ('header', 'default', 2)) + '<w:titlePg/>'
    words = 'The parties agree to the terms set out in this agreement. ' * 8
    body = (para(words) + f'<w:p><w:pPr>{section(False, first)}</w:pPr></w:p>' + para(words) + f'<w:p><w:pPr>{section(False, second)}</w:pPr></w:p>'
            + para(words) + section(False, third))
    return pack(f'<w:body>{body}</w:body>', parts, rels, settings='<w:evenAndOddHeaders/>')


FILES = {
    'contents-sdt-ar': lambda: contents('sdt'),
    'contents-field-en': lambda: contents('bare'),
    'contents-simple-en': lambda: contents('simple'),
    'letterhead-ar': letterhead,
    'watermark-en': watermark,
    'background-en': background,
    'colour-en': colour,
    'sections-en': sections,
}

if __name__ == '__main__':
    for name, make in FILES.items():
        with open(f'{sys.argv[1]}/{name}.docx', 'wb') as out:
            out.write(make())
