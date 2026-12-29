"""Makes kinetica.vsix: python pack.py OUTPUT. A .vsix is a zip with two lists; nothing else is needed."""
import json, os, sys, zipfile
from xml.sax.saxutils import quoteattr, escape

here = os.path.dirname(os.path.abspath(__file__))
p = json.load(open(os.path.join(here, "package.json"), encoding="utf8"))
files = ["package.json", "extension.js", "answers.js", "language.json", "kinetica.tmLanguage.json", "README.md", "LICENSE"]
manifest = f"""<?xml version="1.0" encoding="utf-8"?>
<PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011">
<Metadata><Identity Language="en-US" Id={quoteattr(p["name"])} Version={quoteattr(p["version"])} Publisher={quoteattr(p["publisher"])}/>
<DisplayName>{escape(p["displayName"])}</DisplayName><Description xml:space="preserve">{escape(p["description"])}</Description>
<Categories>{",".join(p["categories"])}</Categories>
<Properties><Property Id="Microsoft.VisualStudio.Code.Engine" Value={quoteattr(p["engines"]["vscode"])}/></Properties></Metadata>
<Installation><InstallationTarget Id="Microsoft.VisualStudio.Code"/></Installation><Dependencies/>
<Assets><Asset Type="Microsoft.VisualStudio.Code.Manifest" Path="extension/package.json" Addressable="true"/>
<Asset Type="Microsoft.VisualStudio.Services.Content.Details" Path="extension/README.md" Addressable="true"/></Assets>
</PackageManifest>"""
types = '<?xml version="1.0" encoding="utf-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">' + "".join(f'<Default Extension="{e}" ContentType="{t}"/>' for e, t in [("json", "application/json"), ("js", "application/javascript"), ("md", "text/markdown"), ("vsixmanifest", "text/xml")]) + '<Override PartName="/extension/LICENSE" ContentType="text/plain"/></Types>'
with zipfile.ZipFile(sys.argv[1], "w", zipfile.ZIP_DEFLATED) as z:
    z.writestr("[Content_Types].xml", types)
    z.writestr("extension.vsixmanifest", manifest)
    for f in files:
        z.write(os.path.join(here, f), "extension/" + f)
