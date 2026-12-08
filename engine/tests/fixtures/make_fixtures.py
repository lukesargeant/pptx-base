#!/usr/bin/env python3
"""Writes the .pptx fixtures the engine's tests read, in the XML shapes
presentation software writes: no whitespace between elements, mc:Ignorable
namespaces, rsid-free runs with lang and dirty attributes, theme fonts and
colours, placeholders that inherit their place from the layout. Standard
library only.

    python3 make_fixtures.py

Zip timestamps are fixed, so regenerating gives the same bytes unless this
script changed.
"""

import os
import posixpath
import struct
import zipfile
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))

A = "http://schemas.openxmlformats.org/drawingml/2006/main"
R = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
P = "http://schemas.openxmlformats.org/presentationml/2006/main"
PKG = "http://schemas.openxmlformats.org/package/2006/relationships"
CT = "http://schemas.openxmlformats.org/package/2006/content-types"
DECL = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\r\n'
NS = f'xmlns:a="{A}" xmlns:r="{R}" xmlns:p="{P}"'

T = "application/vnd.openxmlformats-officedocument."
T_PRES = T + "presentationml.presentation.main+xml"
T_SLIDE = T + "presentationml.slide+xml"
T_LAYOUT = T + "presentationml.slideLayout+xml"
T_MASTER = T + "presentationml.slideMaster+xml"
T_NOTES = T + "presentationml.notesSlide+xml"
T_NMASTER = T + "presentationml.notesMaster+xml"
T_THEME = T + "theme+xml"
T_PROPS = T + "presentationml.presProps+xml"
T_VIEW = T + "presentationml.viewProps+xml"
T_TABLES = T + "presentationml.tableStyles+xml"
T_CORE = "application/vnd.openxmlformats-package.core-properties+xml"
T_APP = T + "extended-properties+xml"
T_CHART = T + "drawingml.chart+xml"
T_DDATA = T + "drawingml.diagramData+xml"
T_DLAYOUT = T + "drawingml.diagramLayout+xml"
T_DSTYLE = T + "drawingml.diagramStyle+xml"
T_DCOLORS = T + "drawingml.diagramColors+xml"
T_DDRAW = "application/vnd.ms-office.drawingml.diagramDrawing+xml"
T_AUTHORS = T + "presentationml.commentAuthors+xml"
T_COMMENTS = T + "presentationml.comments+xml"


def png(w, h, rgb):
    """A small solid PNG."""
    raw = b"".join(b"\x00" + bytes(rgb) * w for _ in range(h))

    def chunk(kind, data):
        c = kind + data
        return struct.pack(">I", len(data)) + c + struct.pack(">I", zlib.crc32(c) & 0xFFFFFFFF)

    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")


def write(name, parts):
    path = os.path.join(HERE, name)
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
        for part, data in parts:
            info = zipfile.ZipInfo(part, date_time=(1980, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            z.writestr(info, data if isinstance(data, bytes) else data.encode("utf-8"))
    print("wrote", name)


class Package:
    """Parts, their content types and relationships, with targets written
    relative to the owning part as presentation software writes them."""

    def __init__(self):
        self.parts = []
        self.types = {}
        self.rels = {}
        self.defaults = {"rels": "application/vnd.openxmlformats-package.relationships+xml", "xml": "application/xml"}

    def add(self, path, data, ctype=None):
        self.parts.append((path, data))
        if ctype:
            self.types[path] = ctype

    def rel(self, src, kind, target, mode=None):
        lst = self.rels.setdefault(src, [])
        rid = f"rId{len(lst) + 1}"
        full = kind if kind.startswith("http") else f"{R}/{kind}"
        if mode:
            t = target
        else:
            base = posixpath.dirname(src)
            t = posixpath.relpath(target, base) if base else target
        lst.append((rid, full, t, mode))
        return rid

    def build(self):
        out = []
        d = "".join(f'<Default Extension="{e}" ContentType="{t}"/>' for e, t in self.defaults.items())
        o = "".join(f'<Override PartName="/{p}" ContentType="{t}"/>' for p, t in self.types.items())
        out.append(("[Content_Types].xml", f'{DECL}<Types xmlns="{CT}">{d}{o}</Types>'))
        for src, lst in self.rels.items():
            rp = posixpath.join(posixpath.dirname(src), "_rels", posixpath.basename(src) + ".rels") if src else "_rels/.rels"
            body = "".join(f'<Relationship Id="{i}" Type="{k}" Target="{t}"' + (f' TargetMode="{m}"' if m else "") + "/>" for i, k, t, m in lst)
            out.append((rp, f'{DECL}<Relationships xmlns="{PKG}">{body}</Relationships>'))
        return out[:1] + [r for r in out[1:] if r[0] == "_rels/.rels"] + self.parts + [r for r in out[1:] if r[0] != "_rels/.rels"]


# ---- DrawingML pieces --------------------------------------------------------

LANG = 'lang="en-GB" dirty="0"'


def run(text, attrs="", inner=""):
    return f"<a:r><a:rPr {LANG}{(' ' + attrs) if attrs else ''}{'>' + inner + '</a:rPr>' if inner else '/>'}<a:t>{text}</a:t></a:r>"


def para(*runs, ppr="", end=f"<a:endParaRPr {LANG}/>"):
    return f"<a:p>{ppr}{''.join(runs)}{end}</a:p>"


def body(*paras, bodypr="<a:bodyPr/>", lst="<a:lstStyle/>"):
    return f"<p:txBody>{bodypr}{lst}{''.join(paras)}</p:txBody>"


def xfrm(x, y, cx, cy, rot=None):
    r = f' rot="{rot}"' if rot else ""
    return f'<a:xfrm{r}><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>'


def sp(id_, name, sppr="", txbody="", ph=None, style="", txbox=False, locks=""):
    nv = f'<p:nvPr><p:ph {ph}/></p:nvPr>' if ph else "<p:nvPr/>"
    c = '<p:cNvSpPr txBox="1"/>' if txbox else (f"<p:cNvSpPr>{locks}</p:cNvSpPr>" if locks else "<p:cNvSpPr/>")
    return f'<p:sp><p:nvSpPr><p:cNvPr id="{id_}" name="{name}"/>{c}{nv}</p:nvSpPr><p:spPr>{sppr}</p:spPr>{style}{txbody}</p:sp>'


def solid(c):
    return f'<a:solidFill><a:srgbClr val="{c}"/></a:solidFill>'


def scheme(c, mods=""):
    return f'<a:solidFill><a:schemeClr val="{c}">{mods}</a:schemeClr></a:solidFill>' if mods else f'<a:solidFill><a:schemeClr val="{c}"/></a:solidFill>'


STYLE = '<p:style><a:lnRef idx="2"><a:schemeClr val="accent1"><a:shade val="50000"/></a:schemeClr></a:lnRef><a:fillRef idx="1"><a:schemeClr val="accent1"/></a:fillRef><a:effectRef idx="0"><a:schemeClr val="accent1"/></a:effectRef><a:fontRef idx="minor"><a:schemeClr val="lt1"/></a:fontRef></p:style>'
GRP = '<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>'
MC = 'xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main" mc:Ignorable="p14"'
CLRMAP = 'bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"'


def slide(shapes, extra="", attrs=""):
    return f"{DECL}<p:sld {NS}{(' ' + attrs) if attrs else ''}><p:cSld><p:spTree>{GRP}{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>{extra}</p:sld>"


THEME = (
    f'{DECL}<a:theme xmlns:a="{A}" name="Harbour"><a:themeElements>'
    '<a:clrScheme name="Harbour"><a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1><a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1>'
    '<a:dk2><a:srgbClr val="0E2841"/></a:dk2><a:lt2><a:srgbClr val="E8E8E8"/></a:lt2><a:accent1><a:srgbClr val="156082"/></a:accent1><a:accent2><a:srgbClr val="E97132"/></a:accent2>'
    '<a:accent3><a:srgbClr val="196B24"/></a:accent3><a:accent4><a:srgbClr val="0F9ED5"/></a:accent4><a:accent5><a:srgbClr val="A02B93"/></a:accent5><a:accent6><a:srgbClr val="4EA72E"/></a:accent6>'
    '<a:hlink><a:srgbClr val="467886"/></a:hlink><a:folHlink><a:srgbClr val="96607D"/></a:folHlink></a:clrScheme>'
    '<a:fontScheme name="Harbour"><a:majorFont><a:latin typeface="Georgia" panose="02040502050405020303"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont>'
    '<a:minorFont><a:latin typeface="Verdana" panose="020B0604030504040204"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont></a:fontScheme>'
    '<a:fmtScheme name="Harbour"><a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill>'
    '<a:gradFill rotWithShape="1"><a:gsLst><a:gs pos="0"><a:schemeClr val="phClr"><a:lumMod val="110000"/></a:schemeClr></a:gs><a:gs pos="100000"><a:schemeClr val="phClr"><a:shade val="78000"/></a:schemeClr></a:gs></a:gsLst><a:lin ang="5400000" scaled="0"/></a:gradFill>'
    '<a:solidFill><a:schemeClr val="phClr"><a:shade val="80000"/></a:schemeClr></a:solidFill></a:fillStyleLst>'
    '<a:lnStyleLst><a:ln w="12700" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:prstDash val="solid"/><a:miter lim="800000"/></a:ln>'
    '<a:ln w="19050" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:prstDash val="solid"/><a:miter lim="800000"/></a:ln>'
    '<a:ln w="38100" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:prstDash val="solid"/><a:miter lim="800000"/></a:ln></a:lnStyleLst>'
    '<a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst><a:outerShdw blurRad="57150" dist="19050" dir="5400000" algn="ctr" rotWithShape="0"><a:srgbClr val="000000"><a:alpha val="63000"/></a:srgbClr></a:outerShdw></a:effectLst></a:effectStyle></a:effectStyleLst>'
    '<a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"><a:tint val="95000"/></a:schemeClr></a:solidFill><a:solidFill><a:schemeClr val="phClr"><a:shade val="85000"/></a:schemeClr></a:solidFill></a:bgFillStyleLst></a:fmtScheme>'
    "</a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>"
)


def lvl(n, sz, mar, bullet='<a:buFont typeface="Arial" panose="020B0604020202020204"/><a:buChar char="•"/>'):
    return (
        f'<a:lvl{n}pPr marL="{mar}" indent="-228600" algn="l" defTabSz="914400" rtl="0" eaLnBrk="1" latinLnBrk="0" hangingPunct="1"><a:lnSpc><a:spcPct val="90000"/></a:lnSpc>'
        f'<a:spcBef><a:spcPts val="1000"/></a:spcBef>{bullet}<a:defRPr sz="{sz}" kern="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/><a:ea typeface="+mn-ea"/><a:cs typeface="+mn-cs"/></a:defRPr></a:lvl{n}pPr>'
    )


def master(layout_rids):
    body_style = "".join(lvl(n, s, m) for n, s, m in [(1, 2800, 228600), (2, 2400, 685800), (3, 2000, 1143000), (4, 1800, 1600200), (5, 1800, 2057400)])
    title = sp(2, "Title Placeholder 1", xfrm(838200, 365125, 10515600, 1325563) + '<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>', body(para(run("Click to edit Master title style")), bodypr='<a:bodyPr vert="horz" lIns="91440" tIns="45720" rIns="91440" bIns="45720" rtlCol="0" anchor="ctr"><a:normAutofit/></a:bodyPr>'), ph='type="title"', locks='<a:spLocks noGrp="1"/>')
    text = sp(3, "Text Placeholder 2", xfrm(838200, 1825625, 10515600, 4351338) + '<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>', body(para(run("Click to edit Master text styles"), ppr='<a:pPr lvl="0"/>'), para(run("Second level"), ppr='<a:pPr lvl="1"/>'), bodypr='<a:bodyPr vert="horz" lIns="91440" tIns="45720" rIns="91440" bIns="45720" rtlCol="0"><a:normAutofit/></a:bodyPr>'), ph='type="body" idx="1"', locks='<a:spLocks noGrp="1"/>')
    small = '<a:lstStyle><a:lvl1pPr algn="r"><a:defRPr sz="1200"><a:solidFill><a:schemeClr val="tx1"><a:tint val="75000"/></a:schemeClr></a:solidFill></a:defRPr></a:lvl1pPr></a:lstStyle>'
    num = sp(4, "Slide Number Placeholder 3", xfrm(8610600, 6356350, 2743200, 365125) + '<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>', body(f'<a:p><a:fld id="{{B6F15528-21DE-4FAA-801E-634DDDAF4B2B}}" type="slidenum"><a:rPr {LANG}/><a:t>‹#›</a:t></a:fld><a:endParaRPr {LANG}/></a:p>', bodypr='<a:bodyPr anchor="ctr"/>', lst=small), ph='type="sldNum" sz="quarter" idx="4"', locks='<a:spLocks noGrp="1"/>')
    # A decoration every slide shows: an accent bar along the bottom.
    bar = sp(7, "Accent Bar", xfrm(0, 6705600, 12192000, 152400) + '<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>' + scheme("accent1") + "<a:ln><a:noFill/></a:ln>")
    ids = "".join(f'<p:sldLayoutId id="{2147483649 + i}" r:id="{r}"/>' for i, r in enumerate(layout_rids))
    other = '<a:defPPr><a:defRPr lang="en-US"/></a:defPPr><a:lvl1pPr marL="0" algn="l" defTabSz="914400" rtl="0" eaLnBrk="1" latinLnBrk="0" hangingPunct="1"><a:defRPr sz="1800" kern="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/><a:ea typeface="+mn-ea"/><a:cs typeface="+mn-cs"/></a:defRPr></a:lvl1pPr>'
    return (
        f'{DECL}<p:sldMaster {NS}><p:cSld><p:bg><p:bgRef idx="1001"><a:schemeClr val="bg1"/></p:bgRef></p:bg><p:spTree>{GRP}{title}{text}{num}{bar}</p:spTree></p:cSld>'
        f'<p:clrMap {CLRMAP}/><p:sldLayoutIdLst>{ids}</p:sldLayoutIdLst><p:txStyles><p:titleStyle><a:lvl1pPr algn="l" defTabSz="914400" rtl="0" eaLnBrk="1" latinLnBrk="0" hangingPunct="1"><a:lnSpc><a:spcPct val="90000"/></a:lnSpc><a:spcBef><a:spcPct val="0"/></a:spcBef><a:buNone/>'
        '<a:defRPr sz="4400" kern="1200"><a:solidFill><a:schemeClr val="tx2"/></a:solidFill><a:latin typeface="+mj-lt"/><a:ea typeface="+mj-ea"/><a:cs typeface="+mj-cs"/></a:defRPr></a:lvl1pPr></p:titleStyle>'
        f"<p:bodyStyle>{body_style}</p:bodyStyle><p:otherStyle>{other}</p:otherStyle></p:txStyles></p:sldMaster>"
    )


def layout(name, kind, shapes, attrs=""):
    return f'{DECL}<p:sldLayout {NS} type="{kind}" preserve="1"{attrs}><p:cSld name="{name}"><p:spTree>{GRP}{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>'


def layouts():
    title = layout(
        "Title Slide",
        "title",
        sp(2, "Title 1", xfrm(1524000, 1122363, 9144000, 2387600), body(para(run("Click to edit Master title style")), bodypr='<a:bodyPr anchor="b"/>', lst='<a:lstStyle><a:lvl1pPr algn="ctr"><a:defRPr sz="6000"/></a:lvl1pPr></a:lstStyle>'), ph='type="ctrTitle"', locks='<a:spLocks noGrp="1"/>')
        + sp(3, "Subtitle 2", xfrm(1524000, 3602038, 9144000, 1655762), body(para(run("Click to edit Master subtitle style")), lst='<a:lstStyle><a:lvl1pPr marL="0" indent="0" algn="ctr"><a:buNone/><a:defRPr sz="2400"/></a:lvl1pPr></a:lstStyle>'), ph='type="subTitle" idx="1"', locks='<a:spLocks noGrp="1"/>'),
    )
    content = layout(
        "Title and Content",
        "obj",
        sp(2, "Title 1", "", body(para(run("Click to edit Master title style"))), ph='type="title"', locks='<a:spLocks noGrp="1"/>')
        + sp(3, "Content Placeholder 2", "", body(para(run("Click to edit Master text styles"), ppr='<a:pPr lvl="0"/>')), ph='idx="1"', locks='<a:spLocks noGrp="1"/>'),
    )
    blank = layout("Blank", "blank", "")
    return [title, content, blank]


TABLE_STYLE = (
    f'{DECL}<a:tblStyleLst xmlns:a="{A}" def="{{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}}"><a:tblStyle styleId="{{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}}" styleName="Medium Style 2 - Accent 1">'
    '<a:wholeTbl><a:tcTxStyle><a:fontRef idx="minor"><a:prstClr val="black"/></a:fontRef><a:schemeClr val="dk1"/></a:tcTxStyle><a:tcStyle><a:tcBdr>'
    '<a:left><a:ln w="12700" cmpd="sng"><a:solidFill><a:schemeClr val="lt1"/></a:solidFill></a:ln></a:left><a:right><a:ln w="12700" cmpd="sng"><a:solidFill><a:schemeClr val="lt1"/></a:solidFill></a:ln></a:right>'
    '<a:top><a:ln w="12700" cmpd="sng"><a:solidFill><a:schemeClr val="lt1"/></a:solidFill></a:ln></a:top><a:bottom><a:ln w="12700" cmpd="sng"><a:solidFill><a:schemeClr val="lt1"/></a:solidFill></a:ln></a:bottom>'
    '<a:insideH><a:ln w="12700" cmpd="sng"><a:solidFill><a:schemeClr val="lt1"/></a:solidFill></a:ln></a:insideH><a:insideV><a:ln w="12700" cmpd="sng"><a:solidFill><a:schemeClr val="lt1"/></a:solidFill></a:ln></a:insideV></a:tcBdr>'
    '<a:fill><a:solidFill><a:schemeClr val="accent1"><a:tint val="20000"/></a:schemeClr></a:solidFill></a:fill></a:tcStyle></a:wholeTbl>'
    '<a:band1H><a:tcStyle><a:tcBdr/><a:fill><a:solidFill><a:schemeClr val="accent1"><a:tint val="40000"/></a:schemeClr></a:solidFill></a:fill></a:tcStyle></a:band1H>'
    '<a:firstRow><a:tcTxStyle b="on"><a:fontRef idx="minor"><a:prstClr val="black"/></a:fontRef><a:schemeClr val="lt1"/></a:tcTxStyle><a:tcStyle><a:tcBdr><a:bottom><a:ln w="38100" cmpd="sng"><a:solidFill><a:schemeClr val="lt1"/></a:solidFill></a:ln></a:bottom></a:tcBdr>'
    '<a:fill><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></a:fill></a:tcStyle></a:firstRow></a:tblStyle></a:tblStyleLst>'
)


def table_frame(id_):
    cells = [["Stall", "Night", "Lanterns"], ["Paper boats", "Friday", "120"], ["Glow kites", "Saturday", "85"]]
    rows = ""
    for r in cells:
        tcs = "".join(f'<a:tc><a:txBody><a:bodyPr/><a:lstStyle/>{para(run(c))}</a:txBody><a:tcPr/></a:tc>' for c in r)
        rows += f'<a:tr h="370840">{tcs}</a:tr>'
    grid = "".join('<a:gridCol w="1828800"/>' for _ in range(3))
    return (
        f'<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="{id_}" name="Table {id_}"/><p:cNvGraphicFramePr><a:graphicFrameLocks noGrp="1"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr>'
        f'<p:xfrm><a:off x="6400800" y="3657600"/><a:ext cx="5486400" cy="1112520"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table">'
        f'<a:tbl><a:tblPr firstRow="1" bandRow="1"><a:tableStyleId>{{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}}</a:tableStyleId></a:tblPr><a:tblGrid>{grid}</a:tblGrid>{rows}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>'
    )


def notes(text, slide_num_text="1"):
    return (
        f'{DECL}<p:notes {NS}><p:cSld><p:spTree>{GRP}'
        '<p:sp><p:nvSpPr><p:cNvPr id="2" name="Slide Image Placeholder 1"/><p:cNvSpPr><a:spLocks noGrp="1" noRot="1" noChangeAspect="1"/></p:cNvSpPr><p:nvPr><p:ph type="sldImg"/></p:nvPr></p:nvSpPr><p:spPr/></p:sp>'
        + sp(3, "Notes Placeholder 2", "", body(para(run(text))), ph='type="body" idx="1"', locks='<a:spLocks noGrp="1"/>')
        + f'</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>'
    )


NOTES_MASTER = (
    f'{DECL}<p:notesMaster {NS}><p:cSld><p:bg><p:bgRef idx="1001"><a:schemeClr val="bg1"/></p:bgRef></p:bg><p:spTree>{GRP}'
    + sp(2, "Notes Placeholder 1", xfrm(685800, 4400550, 5486400, 3600450), body(para(run("Click to edit Master text styles"))), ph='type="body" sz="quarter" idx="1"', locks='<a:spLocks noGrp="1"/>')
    + f'</p:spTree></p:cSld><p:clrMap {CLRMAP}/><p:notesStyle><a:lvl1pPr marL="0" algn="l" defTabSz="914400" rtl="0" eaLnBrk="1" latinLnBrk="0" hangingPunct="1"><a:defRPr sz="1200" kern="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl1pPr></p:notesStyle></p:notesMaster>'
)

DGM = "http://schemas.openxmlformats.org/drawingml/2006/diagram"
DSP = "http://schemas.microsoft.com/office/drawing/2008/diagram"


def smartart_parts(pkg, slide_part, prefix):
    """A two-step process diagram with the drawing presentation software saves for it."""
    d = f"{prefix}diagrams/"
    data = (
        f'{DECL}<dgm:dataModel xmlns:dgm="{DGM}" xmlns:a="{A}"><dgm:ptLst><dgm:pt modelId="{{1}}" type="doc"><dgm:prSet/><dgm:spPr/><dgm:t><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="en-GB"/></a:p></dgm:t></dgm:pt>'
        f'<dgm:pt modelId="{{2}}"><dgm:prSet/><dgm:spPr/><dgm:t><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-GB"/><a:t>Light</a:t></a:r></a:p></dgm:t></dgm:pt>'
        f'<dgm:pt modelId="{{3}}"><dgm:prSet/><dgm:spPr/><dgm:t><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-GB"/><a:t>Launch</a:t></a:r></a:p></dgm:t></dgm:pt></dgm:ptLst>'
        f'<dgm:cxnLst><dgm:cxn modelId="{{4}}" srcId="{{1}}" destId="{{2}}" srcOrd="0" destOrd="0"/><dgm:cxn modelId="{{5}}" srcId="{{1}}" destId="{{3}}" srcOrd="1" destOrd="0"/></dgm:cxnLst><dgm:bg/><dgm:whole/>'
        f'<dgm:extLst><a:ext uri="http://schemas.microsoft.com/office/drawing/2008/diagram"><dsp:dataModelExt xmlns:dsp="{DSP}" relId="RELID" minVer="http://schemas.openxmlformats.org/drawingml/2006/diagram"/></a:ext></dgm:extLst></dgm:dataModel>'
    )
    lay = f'{DECL}<dgm:layoutDef xmlns:dgm="{DGM}" xmlns:a="{A}" uniqueId="urn:microsoft.com/office/officeart/2005/8/layout/process1"><dgm:title val=""/><dgm:desc val=""/><dgm:layoutNode name="Name0"/></dgm:layoutDef>'
    qs = f'{DECL}<dgm:styleDef xmlns:dgm="{DGM}" xmlns:a="{A}" uniqueId="urn:microsoft.com/office/officeart/2005/8/quickstyle/simple1"><dgm:title val=""/><dgm:desc val=""/><dgm:scene3d><a:camera prst="orthographicFront"/><a:lightRig rig="threePt" dir="t"/></dgm:scene3d></dgm:styleDef>'
    cs = f'{DECL}<dgm:colorsDef xmlns:dgm="{DGM}" xmlns:a="{A}" uniqueId="urn:microsoft.com/office/officeart/2005/8/colors/accent1_2"><dgm:title val=""/><dgm:desc val=""/></dgm:colorsDef>'
    box = lambda i, x, label: (
        f'<dsp:sp modelId="{{{i}}}"><dsp:nvSpPr><dsp:cNvPr id="0" name=""/><dsp:cNvSpPr/></dsp:nvSpPr><dsp:spPr><a:xfrm><a:off x="{x}" y="0"/><a:ext cx="1828800" cy="914400"/></a:xfrm><a:prstGeom prst="roundRect"><a:avLst/></a:prstGeom>'
        f'<a:solidFill><a:schemeClr val="accent2"/></a:solidFill><a:ln><a:noFill/></a:ln></dsp:spPr><dsp:style><a:lnRef idx="0"><a:scrgbClr r="0" g="0" b="0"/></a:lnRef><a:fillRef idx="1"><a:scrgbClr r="0" g="0" b="0"/></a:fillRef><a:effectRef idx="0"><a:scrgbClr r="0" g="0" b="0"/></a:effectRef><a:fontRef idx="minor"><a:schemeClr val="lt1"/></a:fontRef></dsp:style>'
        f'<dsp:txBody><a:bodyPr anchor="ctr"/><a:lstStyle/><a:p><a:pPr algn="ctr"/><a:r><a:rPr lang="en-GB" sz="2000"/><a:t>{label}</a:t></a:r></a:p></dsp:txBody><dsp:txXfrm><a:off x="{x}" y="0"/><a:ext cx="1828800" cy="914400"/></dsp:txXfrm></dsp:sp>'
    )
    drawing = f'{DECL}<dsp:drawing xmlns:dgm="{DGM}" xmlns:dsp="{DSP}" xmlns:a="{A}"><dsp:spTree><dsp:nvGrpSpPr><dsp:cNvPr id="0" name=""/><dsp:cNvGrpSpPr/></dsp:nvGrpSpPr><dsp:grpSpPr/>{box(2, 0, "Light")}{box(3, 2286000, "Launch")}</dsp:spTree></dsp:drawing>'
    dm = pkg.rel(slide_part, "diagramData", d + "data1.xml")
    lo = pkg.rel(slide_part, "diagramLayout", d + "layout1.xml")
    q = pkg.rel(slide_part, "diagramQuickStyle", d + "quickStyle1.xml")
    c = pkg.rel(slide_part, "diagramColors", d + "colors1.xml")
    dr = pkg.rel(slide_part, "http://schemas.microsoft.com/office/2007/relationships/diagramDrawing", d + "drawing1.xml")
    pkg.add(d + "data1.xml", data.replace("RELID", dr), T_DDATA)
    pkg.add(d + "layout1.xml", lay, T_DLAYOUT)
    pkg.add(d + "quickStyle1.xml", qs, T_DSTYLE)
    pkg.add(d + "colors1.xml", cs, T_DCOLORS)
    pkg.add(d + "drawing1.xml", drawing, T_DDRAW)
    return (
        f'<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="9" name="Diagram 8"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="838200" y="4800600"/><a:ext cx="4114800" cy="914400"/></p:xfrm>'
        f'<a:graphic><a:graphicData uri="{DGM}"><dgm:relIds xmlns:dgm="{DGM}" r:dm="{dm}" r:lo="{lo}" r:qs="{q}" r:cs="{c}"/></a:graphicData></a:graphic></p:graphicFrame>'
    )


def deck(names, unsupported=False):
    """The presentation. `names` maps roles to part names, so a variant can
    put every part somewhere unusual."""
    pkg = Package()
    pkg.defaults["png"] = "image/png"
    n = names
    pres, master_p, theme_p = n["pres"], n["master"], n["theme"]
    pkg.rel("", "officeDocument", pres)
    pkg.rel("", "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties", "docProps/core.xml")
    pkg.rel("", "extended-properties", "docProps/app.xml")
    m_rid = pkg.rel(pres, "slideMaster", master_p)
    nm_rid = pkg.rel(pres, "notesMaster", n["notesMaster"])
    lays = layouts()
    lay_rids = []
    for i, x in enumerate(lays):
        lp = n["layout"].format(i + 1)
        lay_rids.append(pkg.rel(master_p, "slideLayout", lp))
        pkg.rel(lp, "slideMaster", master_p)
        pkg.add(lp, x, T_LAYOUT)
    pkg.rel(master_p, "theme", theme_p)
    pkg.add(master_p, master(lay_rids), T_MASTER)
    pkg.add(theme_p, THEME, T_THEME)
    pkg.add(n["notesMaster"], NOTES_MASTER, T_NMASTER)
    pkg.rel(n["notesMaster"], "theme", n["theme2"])
    pkg.add(n["theme2"], THEME, T_THEME)

    img = png(8, 6, (21, 96, 130))
    pkg.add(n["media"], img)

    slides = []
    # 1: title slide.
    s1 = sp(2, "Title 1", "", body(para(run("Harbour Lights Festival"))), ph='type="ctrTitle"', locks='<a:spLocks noGrp="1"/>') + sp(3, "Subtitle 2", "", body(para(run("Lantern trail &amp; night market"))), ph='type="subTitle" idx="1"', locks='<a:spLocks noGrp="1"/>')
    slides.append(("title", slide(s1), "Welcome everyone. Lanterns go up at dusk."))
    # 2: title and content, bullets with levels, a numbered text box and a picture.
    bullets = body(
        para(run("Lantern making in the boathouse")),
        para(run("Bring a jar"), ppr='<a:pPr lvl="1"/>'),
        para(run("Night market on the quay")),
        para(run("Fireworks at "), run("ten", 'b="1"'), run(" sharp")),
    )
    numbered = sp(5, "TextBox 4", xfrm(7315200, 1828800, 4114800, 1371600) + '<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/>', body(*(para(run(t), ppr='<a:pPr marL="342900" indent="-342900"><a:buFont typeface="+mj-lt"/><a:buAutoNum type="arabicPeriod"/></a:pPr>') for t in ["Arrive", "Light", "Launch"]), bodypr='<a:bodyPr wrap="square" rtlCol="0"><a:spAutoFit/></a:bodyPr>'), txbox=True)
    pic = '<p:pic><p:nvPicPr><p:cNvPr id="6" name="Picture 5" descr="A blue lantern"/><p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="IMG"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>' + xfrm(7315200, 3657600, 1828800, 1371600) + '<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>'
    s2 = sp(2, "Title 1", "", body(para(run("Programme"))), ph='type="title"', locks='<a:spLocks noGrp="1"/>') + sp(3, "Content Placeholder 2", xfrm(838200, 1825625, 6096000, 4351338), bullets, ph='idx="1"', locks='<a:spLocks noGrp="1"/>') + numbered + pic
    slides.append(("content", slide(s2), "Mention the jar amnesty."))
    # 3: blank, with shapes of every kind.
    box = sp(2, "Rounded Rectangle 1", xfrm(838200, 914400, 2743200, 1371600) + '<a:prstGeom prst="roundRect"><a:avLst><a:gd name="adj" fmla="val 25000"/></a:avLst></a:prstGeom>' + solid("E97132") + '<a:ln w="28575"><a:solidFill><a:srgbClr val="7F3A12"/></a:solidFill></a:ln>', body(para(run("Quay stalls", 'sz="2400" b="1"'), ppr='<a:pPr algn="ctr"/>'), bodypr='<a:bodyPr rtlCol="0" anchor="ctr"/>'), style=STYLE)
    oval = sp(3, "Oval 2", xfrm(4114800, 914400, 1371600, 1371600) + '<a:prstGeom prst="ellipse"><a:avLst/></a:prstGeom>', body(para(run("Dusk"), ppr='<a:pPr algn="ctr"/>'), bodypr='<a:bodyPr rtlCol="0" anchor="ctr"/>'), style=STYLE)
    mixed = sp(4, "TextBox 3", xfrm(838200, 2743200, 4572000, 830997) + '<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/>', body(para(run("Tickets: "), run("free", 'i="1"', solid("196B24")), run(" for children", 'sz="1400" u="sng"', '<a:latin typeface="Courier New"/>')), bodypr='<a:bodyPr wrap="square" rtlCol="0"><a:spAutoFit/></a:bodyPr>'), txbox=True)
    group = (
        '<p:grpSp><p:nvGrpSpPr><p:cNvPr id="5" name="Group 4"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="6400800" y="914400"/><a:ext cx="2743200" cy="914400"/><a:chOff x="0" y="0"/><a:chExt cx="5486400" cy="1828800"/></a:xfrm></p:grpSpPr>'
        + sp(6, "Triangle 5", xfrm(0, 0, 1828800, 1828800) + '<a:prstGeom prst="triangle"><a:avLst/></a:prstGeom>' + scheme("accent3"))
        + sp(7, "Star 6", xfrm(3657600, 0, 1828800, 1828800) + '<a:prstGeom prst="star5"><a:avLst/></a:prstGeom>' + scheme("accent2", '<a:lumMod val="75000"/>'))
        + "</p:grpSp>"
    )
    line = '<p:cxnSp><p:nvCxnSpPr><p:cNvPr id="8" name="Straight Arrow Connector 7"/><p:cNvCxnSpPr/><p:nvPr/></p:nvCxnSpPr><p:spPr>' + xfrm(838200, 3810000, 4572000, 0) + '<a:prstGeom prst="line"><a:avLst/></a:prstGeom><a:ln w="19050"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:tailEnd type="triangle"/></a:ln></p:spPr></p:cxnSp>'
    s3_shapes = box + oval + mixed + group + line + table_frame(10)
    slides.append(("blank", s3_shapes, None))
    # 4: a fallback picture for content newer than this format version.
    alt = (
        '<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice xmlns:am3d="http://schemas.microsoft.com/office/drawing/2017/model3d" Requires="am3d">'
        '<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="3" name="3D Model 2"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="1828800" y="1828800"/><a:ext cx="2743200" cy="2057400"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/drawing/2017/model3d"><am3d:model3d r:embed="IMG"/></a:graphicData></a:graphic></p:graphicFrame></mc:Choice>'
        '<mc:Fallback><p:pic><p:nvPicPr><p:cNvPr id="3" name="3D Model 2"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="IMG"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>' + xfrm(1828800, 1828800, 2743200, 2057400) + '<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic></mc:Fallback></mc:AlternateContent>'
    )
    slides.append(("content4", sp(2, "Title 1", "", body(para(run("Lantern in 3D"))), ph='type="title"', locks='<a:spLocks noGrp="1"/>') + alt + "SMARTART", "Pass the lantern round."))

    sld_ids = ""
    nums = []
    for i, (kind, x, note) in enumerate(slides):
        part = n["slide"].format(i + 1)
        lay_index = {"title": 1, "content": 2, "blank": 3, "content4": 2}[kind]
        pkg.rel(part, "slideLayout", n["layout"].format(lay_index))
        if "IMG" in x:
            x = x.replace("IMG", pkg.rel(part, "image", n["media"]))
        if "SMARTART" in x:
            x = x.replace("SMARTART", smartart_parts(pkg, part, n["prefix"]))
        if kind == "blank":
            # Blank slides carry a background of their own.
            x = slide(x).replace("<p:cSld><p:spTree>", '<p:cSld><p:bg><p:bgPr><a:solidFill><a:schemeClr val="bg2"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree>')
        elif not x.startswith(DECL):
            x = slide(x)
        if unsupported and i == 0:
            x = x.replace("</p:clrMapOvr>", '</p:clrMapOvr><p:transition spd="slow"><p:fade/></p:transition><p:timing><p:tnLst><p:par><p:cTn id="1" dur="indefinite" restart="never" nodeType="tmRoot"/></p:par></p:tnLst></p:timing>')
        if unsupported and i == 1:
            cm = pkg.rel(part, "comments", n["prefix"] + "comments/comment1.xml")
            pkg.add(n["prefix"] + "comments/comment1.xml", f'{DECL}<p:cmLst {NS}><p:cm authorId="0" dt="2026-01-05T10:00:00.000" idx="1"><p:pos x="10" y="10"/><p:text>Is the quay booked?</p:text></p:cm></p:cmLst>', T_COMMENTS)
            assert cm
        if unsupported and i == 2:
            ch = pkg.rel(part, "chart", n["prefix"] + "charts/chart1.xml")
            pkg.add(n["prefix"] + "charts/chart1.xml", f'{DECL}<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="{A}" xmlns:r="{R}"><c:chart><c:plotArea><c:layout/><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:ser><c:idx val="0"/><c:order val="0"/><c:val><c:numLit><c:ptCount val="2"/><c:pt idx="0"><c:v>120</c:v></c:pt><c:pt idx="1"><c:v>85</c:v></c:pt></c:numLit></c:val></c:ser><c:axId val="1"/><c:axId val="2"/></c:barChart></c:plotArea></c:chart></c:chartSpace>', T_CHART)
            frame = f'<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="20" name="Chart 19"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="6400800" y="2286000"/><a:ext cx="2743200" cy="1143000"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="{ch}"/></a:graphicData></a:graphic></p:graphicFrame>'
            vid = pkg.rel(part, "video", n["prefix"] + "media/clip1.mp4")
            med = pkg.rel(part, "http://schemas.microsoft.com/office/2007/relationships/media", n["prefix"] + "media/clip1.mp4")
            poster = pkg.rel(part, "image", n["media"])
            pkg.add(n["prefix"] + "media/clip1.mp4", b"\x00\x00\x00\x18ftypmp42" + bytes(range(64)))
            pkg.defaults["mp4"] = "video/mp4"
            video = f'<p:pic><p:nvPicPr><p:cNvPr id="21" name="clip1"><a:hlinkClick r:id="" action="ppaction://media"/></p:cNvPr><p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr><a:videoFile r:link="{vid}"/><p:extLst><p:ext uri="{{DAA4B4D4-6D71-4841-9C94-3DE7FCFB9230}}"><p14:media xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main" r:embed="{med}"/></p:ext></p:extLst></p:nvPr></p:nvPicPr><p:blipFill><a:blip r:embed="{poster}"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>{xfrm(9372600, 2286000, 1828800, 1143000)}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>'
            x = x.replace("</p:spTree>", frame + video + "</p:spTree>")
        pkg.add(part, x, T_SLIDE)
        if note:
            npart = n["notes"].format(i + 1)
            pkg.rel(npart, "notesMaster", n["notesMaster"])
            pkg.rel(npart, "slide", part)
            pkg.rel(part, "notesSlide", npart)
            pkg.add(npart, notes(note), T_NOTES)
        rid = pkg.rel(pres, "slide", part)
        sld_ids += f'<p:sldId id="{256 + i}" r:id="{rid}"/>'
        nums.append(256 + i)
    pkg.rel(pres, "presProps", n["prefix"] + "presProps.xml")
    pkg.rel(pres, "viewProps", n["prefix"] + "viewProps.xml")
    pkg.rel(pres, "theme", theme_p)
    pkg.rel(pres, "tableStyles", n["prefix"] + "tableStyles.xml")
    if unsupported:
        pkg.rel(pres, "commentAuthors", n["prefix"] + "commentAuthors.xml")
        pkg.add(n["prefix"] + "commentAuthors.xml", f'{DECL}<p:cmAuthorLst {NS}><p:cmAuthor id="0" name="Festival Team" initials="FT" lastIdx="1" clrIdx="0"/></p:cmAuthorLst>', T_AUTHORS)
    sections = (
        f'<p:extLst><p:ext uri="{{521415D9-36F7-43E2-AB2F-B90AF26B5E84}}"><p14:sectionLst xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main">'
        f'<p14:section name="Opening" id="{{A1B2C3D4-0000-4000-8000-000000000001}}"><p14:sldIdLst><p14:sldId id="{nums[0]}"/><p14:sldId id="{nums[1]}"/></p14:sldIdLst></p14:section>'
        f'<p14:section name="Details" id="{{A1B2C3D4-0000-4000-8000-000000000002}}"><p14:sldIdLst>' + "".join(f'<p14:sldId id="{x}"/>' for x in nums[2:]) + "</p14:sldIdLst></p14:section></p14:sectionLst></p:ext></p:extLst>"
    )
    default_style = '<p:defaultTextStyle><a:defPPr><a:defRPr lang="en-US"/></a:defPPr><a:lvl1pPr marL="0" algn="l" defTabSz="914400" rtl="0" eaLnBrk="1" latinLnBrk="0" hangingPunct="1"><a:defRPr sz="1800" kern="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/><a:ea typeface="+mn-ea"/><a:cs typeface="+mn-cs"/></a:defRPr></a:lvl1pPr></p:defaultTextStyle>'
    pkg.add(
        pres,
        f'{DECL}<p:presentation {MC} {NS} saveSubsetFonts="1"><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="{m_rid}"/></p:sldMasterIdLst><p:notesMasterIdLst><p:notesMasterId r:id="{nm_rid}"/></p:notesMasterIdLst>'
        f'<p:sldIdLst>{sld_ids}</p:sldIdLst><p:sldSz cx="12192000" cy="6858000"/><p:notesSz cx="6858000" cy="9144000"/>{default_style}{sections}</p:presentation>',
        T_PRES,
    )
    pkg.add(n["prefix"] + "presProps.xml", f"{DECL}<p:presentationPr {NS}/>", T_PROPS)
    pkg.add(n["prefix"] + "viewProps.xml", f'{DECL}<p:viewPr {NS}><p:normalViewPr><p:restoredLeft sz="15620"/><p:restoredTop sz="94660"/></p:normalViewPr><p:gridSpacing cx="76200" cy="76200"/></p:viewPr>', T_VIEW)
    pkg.add(n["prefix"] + "tableStyles.xml", TABLE_STYLE, T_TABLES)
    pkg.add("docProps/core.xml", f'{DECL}<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><dc:title>Harbour Lights</dc:title></cp:coreProperties>', T_CORE)
    pkg.add("docProps/app.xml", f'{DECL}<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"><Slides>{len(slides)}</Slides></Properties>', T_APP)
    return pkg.build()


STANDARD = {
    "prefix": "ppt/",
    "pres": "ppt/presentation.xml",
    "master": "ppt/slideMasters/slideMaster1.xml",
    "layout": "ppt/slideLayouts/slideLayout{}.xml",
    "slide": "ppt/slides/slide{}.xml",
    "notes": "ppt/notesSlides/notesSlide{}.xml",
    "notesMaster": "ppt/notesMasters/notesMaster1.xml",
    "theme": "ppt/theme/theme1.xml",
    "theme2": "ppt/theme/theme2.xml",
    "media": "ppt/media/image1.png",
}

# Every part somewhere else: only relationships say where.
RENAMED = {
    "prefix": "deck/",
    "pres": "deck/main.xml",
    "master": "deck/looks/base.xml",
    "layout": "deck/looks/arrangement-{}.xml",
    "slide": "deck/pages/page-{}.xml",
    "notes": "deck/pages/talk/notes-for-{}.xml",
    "notesMaster": "deck/looks/notes-base.xml",
    "theme": "deck/looks/colours.xml",
    "theme2": "deck/looks/notes-colours.xml",
    "media": "deck/pictures/lantern.png",
}

if __name__ == "__main__":
    write("rich.pptx", deck(STANDARD))
    write("renamed.pptx", deck(RENAMED))
    write("unsupported.pptx", deck(STANDARD, unsupported=True))
