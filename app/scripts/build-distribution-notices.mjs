// Windows release licenses and exact unmodified MPL corresponding source packages.
import { readFileSync, writeFileSync, mkdirSync, cpSync, existsSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createHash } from 'node:crypto';
const app=resolve(dirname(fileURLToPath(import.meta.url)),'..');
const out=join(app,'src-tauri/runtime/licenses');
mkdirSync(join(out,'mpl-sources'),{recursive:true});
cpSync(join(app,'../LICENSE'),join(out,'LICENSE.txt'));
for(const name of ['microsoft-vc14-2026-runtime.txt','microsoft-vs2026-buildtools.txt','microsoft-vs2026-community.txt']) cpSync(join(app,'notices/bundled',name),join(out,name));
const terms = ['notices/END-USER.txt', '../LICENSE', 'notices/bundled/microsoft-vc14-2026-runtime.txt']
  .map(name => readFileSync(join(app, name), 'utf8').replaceAll('\r\n', '\n').trimEnd())
  .join('\n\n') + '\n';
writeFileSync(join(out, 'INSTALLER-LICENSE.txt'), terms);
for (const lang of ['zh-CN', 'zh-Hant', 'ja']) {
  const local = [lang, 'vc14-' + lang].map(name =>
    readFileSync(join(app, 'notices/localized', name + '.txt'), 'utf8').replaceAll('\r\n', '\n').trimEnd()).join('\n\n');
  const jump = { 'zh-CN': '下附完整英文原文', 'zh-Hant': '下附完整英文原文', ja: '後半に英語原文を全文掲載' }[lang];
  writeFileSync(join(out, 'TERMS-' + lang + '.txt'), '\uFEFF' + jump + '  ·  Ctrl+Home / Ctrl+End\n\n' + local + '\n\n━━ English · Original ━━\n\n' + terms);
}
cpSync(join(app, 'notices/localized/sources.json'), join(out, 'TERMS-sources.json'));
// The installer reads this generated digest at compile time. The application
// independently computes the same digest from the embedded source texts.
writeFileSync(join(out, 'terms-version.txt'), createHash('sha256').update(terms).digest('hex'));
const guides = join(out, '../guides');
mkdirSync(guides, {recursive: true});
cpSync(join(app, 'notices/START-HERE.txt'), join(guides, 'START-HERE.txt'));
cpSync(join(app,'notices/models'),join(out,'models'),{recursive:true});
cpSync(join(app,'notices/standard/Apache-2.0.txt'),join(out,'models/Apache-2.0.txt'));
cpSync(join(app,'src-tauri/runtime/notices.json'),join(out,'notices.json'));
const notices=JSON.parse(readFileSync(join(out,'notices.json'),'utf8'));
const lock=readFileSync(join(app,'src-tauri/Cargo.lock'),'utf8').split('[[package]]');
const items=notices.sections.flatMap(s=>s.items);
const fonts = notices.sections.find(s => s.id === 'document-fonts')?.items ?? [];
if (new Set(fonts.map(f => f.filename)).size !== 5) throw Error('Incomplete document font inventory');
const fontNotices = ['Document fonts included with office2pdf'];
for (const face of fonts) {
  const [header, license] = face.texts.map(i => notices.texts[i]);
  if (!header || !license?.includes('SIL OPEN FONT LICENSE Version 1.1') || !license.includes('DISCLAIMER') ||
      !header.includes(face.name.startsWith('Noto') ? 'The Noto Project Authors' : 'Reserved Font Name Selawik')) {
    throw Error('Incomplete notice for ' + face.filename);
  }
  fontNotices.push([face.name + ' ' + face.version, face.filename, face.url, header].join('\n'));
}
for (const index of new Set(fonts.map(f => f.texts[1]))) {
  fontNotices.push(fonts.filter(f => f.texts[1] === index).map(f => f.name).join(', ') + '\n\n' + notices.texts[index]);
}
writeFileSync(join(out, 'DOCUMENT-FONTS.txt'), fontNotices.join('\n\n') + '\n');
const sources=[];
for(const item of items.filter(i=>i.license==='MPL-2.0')){
 const entry=lock.find(e=>e.includes(`name = "${item.name}"\n`)&&e.includes(`version = "${item.version}"\n`));
 const expected=entry?.match(/checksum = "([a-f0-9]{64})"/)?.[1];
 if(!expected)throw Error(`No locked source checksum for ${item.name}`);
 const url=`https://static.crates.io/crates/${item.name}/${item.name}-${item.version}.crate`;
 const file=join(out,'mpl-sources',`${item.name}-${item.version}.crate`);
 const data=existsSync(file)?readFileSync(file):Buffer.from(await (await fetch(url)).arrayBuffer());
 const actual=createHash('sha256').update(data).digest('hex');
 if(actual!==expected)throw Error(`MPL source checksum mismatch: ${item.name}`);
 writeFileSync(file,data);sources.push({name:item.name,version:item.version,url,sha256:actual,modified:false});
}
writeFileSync(join(out,'mpl-sources/manifest.json'),JSON.stringify(sources,null,2)+'\n');
writeFileSync(join(out,'MPL-SOURCE.md'),'# MPL-2.0 corresponding source\n\nThe adjacent mpl-sources directory provides the exact, unmodified source packages at no charge. Each .crate is a gzip-compressed tar archive; retain its license. See manifest.json for original URLs and SHA-256.\n');
writeFileSync(join(out,'MICROSOFT-RUNTIME.md'),'# Microsoft runtime components\n\nMicrosoft C++ redistributable DLLs are included unmodified from the installed Visual Studio Redist folder, under Microsoft terms, not MIT. See https://learn.microsoft.com/visualstudio/releases/2026/redistribution and https://learn.microsoft.com/cpp/windows/redistributing-visual-cpp-files . WebView2 is a separately installed Microsoft runtime; the installer can fetch it when missing.\n');
writeFileSync(join(out,'SBOM.json'),JSON.stringify({format:'SeekGrain lightweight SBOM v1',platform:'windows-x64',version:'0.1.0-beta.2',components:items.map(({texts,...item})=>item),mplSources:sources},null,2)+'\n');
console.log(`Distribution notices: ${items.length} components; ${sources.length} verified MPL source packages`);
