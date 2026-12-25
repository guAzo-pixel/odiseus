// What each file is, and its drawing: a chest for a folder, a landscape for a picture, an amphora for the rest.
// The same drawing goes in squares when it is small, and written with letters when it is large (sea.js).
// Sixteen cells wide. Each piece is a colour and then its rectangles: x, y, width and height, in base 17.
const drawn = {
  folder: "d8503a32a123c114ea 8f2c1d17e11de1 ffd08a322cb22c ffe7b87624 10131f7821",
  picture: "f4f1e602gd 6fc0ee13e6 ffe27aa432 2f9a684521364127611881 2f5cff19e2 f2c7771be11c71 e2b05f8c71",
  video: "8a63ea02gc 10131f13211c2143214c2173217c21a321ac21d321dc21 ffc4d215e6 c3224e651676148722",
  sound: "586080506g31ae22cc13ea05g6 aab2d034224321ba22ac21 ff6a4d65465664 10131f7722",
  pdf: "f1efe2209g24cc 9fa6bdb113c212d311 ff4a2e0384 a8210f0721 5a648449814b814d51",
  note: "e9d29a22cc c98f3a01g2 8a5a1e0112f112 c98f3a0dg2 8a5a1e0d12fd12 6b4a1c4581476149814b41",
  sheet: "2fa06e11ee bfead2253228322b32 f1f7ee653268326b32a542a842ab42 d9ffe922c2",
  slides: "a9682c7022 f7ecd202g9 ff8a3c2733 ff5a3c6535 ffc83da337 a9682c0bg13c222e22bc22ce22",
  book: "3f6bff20ce 2440b8202g f4eeda4da2 2440b84fa1 ffc83d636168618522",
  packed: "c9884803gd eab67603g2 8a542709g10fg1 7ec8ff732d06g2403290326143",
  mail: "f3e2b303gb b9964e0321e3211421d4212521c5213621b6214721a72158219821 d3263f6744 ff8a947811",
  other: "e0772f50626242448135a54a825c626e42223113132611b231e313d611 2a120636a1 ffd9a038a1",
};
const ends = {
  picture: "jpg jpeg png gif webp avif heic heif bmp tif tiff svg ico raw dng cr2 cr3 nef arw orf rw2 raf jxl psd xcf",
  video: "mp4 m4v mov mkv webm avi wmv mpg mpeg 3gp mts m2ts ogv", sound: "mp3 m4a flac ogg oga opus wav aac wma aiff mid midi", pdf: "pdf",
  note: "txt md doc docx odt rtf pages log", sheet: "xls xlsx ods csv tsv numbers", slides: "ppt pptx odp key", book: "epub mobi azw azw3 cbz cbr djvu",
  packed: "zip rar 7z tar gz tgz bz2 xz zst iso", mail: "eml msg mbox",
};
// Not an object, which has names of its own: a file can end in ".constructor".
const by_end = new Map(Object.entries(ends).flatMap(([kind, all]) => all.split(" ").map((e) => [e, kind])));
export const kind_of = (name, folder, opens) => (folder ? "folder" : by_end.get(/\.([^.]+)$/.exec(name)?.[1].toLowerCase()) ?? opens ?? "other");

const pieces = (kind) => drawn[kind].split(" ").flatMap((p) => p.slice(6).match(/..../g).map((r) => [`#${p.slice(0, 6)}`, ...[...r].map((n) => parseInt(n, 17))]));
// The colour of each cell, or nothing, and where the drawing ends below.
const kept = {};
export const cells = (kind) => kept[kind] ??= (() => {
  const all = Array(256).fill(null);
  for (const [c, x, y, w, h] of pieces(kind)) for (let j = y; j < y + h; j++) for (let i = x; i < x + w; i++) all[j * 16 + i] = c;
  return { all, end: 1 + Math.floor(all.findLastIndex((c) => c) / 16) };
})();
const say = "http://www.w3.org/2000/svg";
export function picture(kind) {
  const svg = document.createElementNS(say, "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("class", "kind");
  svg.setAttribute("aria-hidden", "true");
  svg.append(...pieces(kind).map(([fill, x, y, width, height]) => { const r = document.createElementNS(say, "rect"); for (const [k, v] of Object.entries({ fill, x, y, width, height })) r.setAttribute(k, v); return r; }));
  return svg;
}
