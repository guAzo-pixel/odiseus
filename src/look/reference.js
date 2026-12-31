// tema(o, a): el CSS del tema con las opciones `o`. `a` = los dibujos de `piezas(o)`, como data:. Las medidas
// salen ya calculadas; las variables solo guardan los dibujos, para que cada uno vaya una vez.
const SUELOS={negro:{f:'#07080c',c:'#11131b',o:'#1c2030',l:'#2a3042',t:'#f4f4ee',s:'#aeb6ca',b:'#5a6480'},azul:{f:'#0a1238',c:'#131d4c',o:'#1b2a63',l:'#2c3a78',t:'#f4f4ee',s:'#b4bddb',b:'#6f80bd'},vino:{f:'#210a1b',c:'#321329',o:'#451a3a',l:'#56304b',t:'#f4f4ee',s:'#c9b6c3',b:'#97808f'},papel:{f:'#f1efe6',c:'#fbfaf4',o:'#dcdfe8',l:'#c4c4bd',t:'#12162a',s:'#4b5268',b:'#737a8f'}};
const MARES={odisea:['#0e1b52','#1a3bc4','#2f63ff','#7db8ff','#ffffff'],olimpo:['#241052','#4c22a6','#7f45f0','#c4a2ff','#ffffff'],ciclope:['#06332a','#0b6a50','#14a877','#8cf0c2','#ffffff'],itaca:['#3a1a08','#8a3d10','#e0701e','#ffbe73','#ffffff']};
const TINTA={odisea:'#1f45e0',olimpo:'#5a2bc9',ciclope:'#0b6a50',itaca:'#8a3d10'};
const OPCIONES={suelo:['negro','azul','vino','papel'],mar:['odisea','olimpo','ciclope','itaca'],casco:['red','blue','olive','gold'],vela:['eye','sun','waves','stripes','letter','plain'],esquinas:['suaves','redondas','rectas'],letra:['normal','grande'],contraste:['normal','alto'],movimiento:['aparato','tranquilo','quieto','vivo'],dibujos:['si','no']};
const canal=h=>[1,3,5].map(i=>parseInt(h.slice(i,i+2),16)),rgba=(h,a)=>`rgba(${canal(h).join(',')},${a})`;
// Los dibujos que hacen falta para estas opciones: nombre => archivo de activos/.
let LETRA='';
// Los botones nuevos de Jellyfin son SVG: [botones, dibujo]. Los hace iconos.py, con los mismos dibujos que la letra de iconos.
const BOTONES=[[["Add"],"M9 1h6v2h-6zM9 3h6v2h-6zM9 5h6v2h-6zM9 7h6v2h-6zM1 9h22v2h-22zM1 11h22v2h-22zM1 13h22v2h-22zM9 15h6v2h-6zM9 17h6v2h-6zM9 19h6v2h-6zM9 21h6v2h-6z"],[["SortByAlpha"],"M5 2h2v2h-2zM13 2h8v2h-8zM3 4h2v2h-2zM7 4h2v2h-2zM19 4h2v2h-2zM3 6h2v2h-2zM7 6h2v2h-2zM17 6h2v2h-2zM3 8h6v2h-6zM15 8h2v2h-2zM3 10h2v2h-2zM7 10h2v2h-2zM13 10h2v2h-2zM3 12h2v2h-2zM7 12h2v2h-2zM13 12h8v2h-8zM1 16h22v2h-22zM3 20h18v2h-18z"],[["ArrowBack"],"M9 3h2v2h-2zM7 5h4v2h-4zM5 7h6v2h-6zM3 9h20v2h-20zM1 11h22v2h-22zM3 13h20v2h-20zM5 15h6v2h-6zM7 17h4v2h-4zM9 19h2v2h-2z"],[["Book"],"M3 4h8v2h-8zM13 4h8v2h-8zM3 6h2v2h-2zM11 6h2v2h-2zM19 6h2v2h-2zM3 8h2v2h-2zM11 8h2v2h-2zM19 8h2v2h-2zM3 10h2v2h-2zM11 10h2v2h-2zM19 10h2v2h-2zM3 12h2v2h-2zM11 12h2v2h-2zM19 12h2v2h-2zM3 14h2v2h-2zM11 14h2v2h-2zM19 14h2v2h-2zM3 16h8v2h-8zM13 16h8v2h-8zM11 18h2v2h-2z"],[["Cast"],"M1 4h22v2h-22zM1 6h2v2h-2zM21 6h2v2h-2zM21 8h2v2h-2zM1 10h4v2h-4zM21 10h2v2h-2zM5 12h2v2h-2zM21 12h2v2h-2zM1 14h2v2h-2zM7 14h2v2h-2zM21 14h2v2h-2zM3 16h2v2h-2zM9 16h2v2h-2zM21 16h2v2h-2zM1 18h2v2h-2zM5 18h2v2h-2zM9 18h2v2h-2zM15 18h8v2h-8z"],[["CastConnected"],"M1 4h22v2h-22zM1 6h2v2h-2zM21 6h2v2h-2zM5 8h14v2h-14zM21 8h2v2h-2zM1 10h4v2h-4zM7 10h12v2h-12zM21 10h2v2h-2zM5 12h2v2h-2zM9 12h10v2h-10zM21 12h2v2h-2zM1 14h2v2h-2zM7 14h2v2h-2zM11 14h8v2h-8zM21 14h2v2h-2zM3 16h2v2h-2zM9 16h2v2h-2zM21 16h2v2h-2zM1 18h2v2h-2zM5 18h2v2h-2zM9 18h2v2h-2zM15 18h8v2h-8z"],[["Check"],"M21 3h2v2h-2zM19 5h4v2h-4zM17 7h4v2h-4zM15 9h4v2h-4zM1 11h2v2h-2zM13 11h4v2h-4zM1 13h4v2h-4zM11 13h4v2h-4zM3 15h4v2h-4zM9 15h4v2h-4zM5 17h6v2h-6zM7 19h2v2h-2z"],[["Schedule"],"M7 3h10v2h-10zM5 5h2v2h-2zM13 5h2v2h-2zM17 5h2v2h-2zM3 7h2v2h-2zM11 7h2v2h-2zM19 7h2v2h-2zM3 9h2v2h-2zM11 9h2v2h-2zM19 9h2v2h-2zM3 11h2v2h-2zM11 11h6v2h-6zM19 11h2v2h-2zM3 13h2v2h-2zM19 13h2v2h-2zM3 15h2v2h-2zM19 15h2v2h-2zM5 17h2v2h-2zM17 17h2v2h-2zM7 19h10v2h-10z"],[["Close"],"M3 3h4v2h-4zM17 3h4v2h-4zM3 5h6v2h-6zM15 5h6v2h-6zM5 7h6v2h-6zM13 7h6v2h-6zM7 9h10v2h-10zM9 11h6v2h-6zM7 13h10v2h-10zM5 15h6v2h-6zM13 15h6v2h-6zM3 17h6v2h-6zM15 17h6v2h-6zM3 19h4v2h-4zM17 19h4v2h-4z"],[["Dashboard"],"M3 3h18v2h-18zM3 5h2v2h-2zM19 5h2v2h-2zM3 7h2v2h-2zM19 7h2v2h-2zM3 9h2v2h-2zM19 9h2v2h-2zM3 11h2v2h-2zM19 11h2v2h-2zM3 13h18v2h-18zM1 15h22v2h-22zM1 17h2v2h-2zM21 17h2v2h-2zM1 19h22v2h-22z"],[["Delete"],"M9 3h6v2h-6zM3 5h18v2h-18zM5 9h14v2h-14zM5 11h2v2h-2zM9 11h2v2h-2zM13 11h2v2h-2zM17 11h2v2h-2zM5 13h2v2h-2zM9 13h2v2h-2zM13 13h2v2h-2zM17 13h2v2h-2zM5 15h2v2h-2zM9 15h2v2h-2zM13 15h2v2h-2zM17 15h2v2h-2zM5 17h2v2h-2zM9 17h2v2h-2zM13 17h2v2h-2zM17 17h2v2h-2zM5 19h14v2h-14z"],[["Album"],"M7 3h10v2h-10zM5 5h14v2h-14zM3 7h18v2h-18zM3 9h8v2h-8zM13 9h8v2h-8zM3 11h6v2h-6zM15 11h6v2h-6zM3 13h8v2h-8zM13 13h8v2h-8zM3 15h18v2h-18zM5 17h14v2h-14zM7 19h10v2h-10z"],[["ArrowDropDown","ExpandMore"],"M3 7h18v2h-18zM5 9h14v2h-14zM7 11h10v2h-10zM9 13h6v2h-6zM11 15h2v2h-2z"],[["Download","FileDownload"],"M11 3h2v2h-2zM11 5h2v2h-2zM11 7h2v2h-2zM5 9h14v2h-14zM7 11h10v2h-10zM9 13h6v2h-6zM11 15h2v2h-2zM3 17h2v2h-2zM19 17h2v2h-2zM3 19h18v2h-18z"],[["Edit"],"M15 3h4v2h-4zM13 5h8v2h-8zM11 7h8v2h-8zM9 9h8v2h-8zM7 11h8v2h-8zM5 13h8v2h-8zM5 15h6v2h-6zM5 17h2v2h-2zM3 19h18v2h-18z"],[["FilterAlt"],"M1 3h22v2h-22zM1 5h2v2h-2zM21 5h2v2h-2zM3 7h2v2h-2zM19 7h2v2h-2zM5 9h2v2h-2zM17 9h2v2h-2zM7 11h2v2h-2zM15 11h2v2h-2zM9 13h2v2h-2zM13 13h2v2h-2zM9 15h2v2h-2zM13 15h2v2h-2zM9 17h2v2h-2zM13 17h2v2h-2zM9 19h6v2h-6z"],[["Folder"],"M3 5h8v2h-8zM3 7h2v2h-2zM11 7h2v2h-2zM3 9h18v2h-18zM3 11h2v2h-2zM19 11h2v2h-2zM3 13h2v2h-2zM19 13h2v2h-2zM3 15h2v2h-2zM19 15h2v2h-2zM3 17h18v2h-18z"],[["ViewModule"],"M3 3h8v2h-8zM13 3h8v2h-8zM3 5h8v2h-8zM13 5h8v2h-8zM3 7h8v2h-8zM13 7h8v2h-8zM3 9h8v2h-8zM13 9h8v2h-8zM3 13h8v2h-8zM13 13h8v2h-8zM3 15h8v2h-8zM13 15h8v2h-8zM3 17h8v2h-8zM13 17h8v2h-8zM3 19h8v2h-8zM13 19h8v2h-8z"],[["Groups"],"M9 4h6v2h-6zM3 6h4v2h-4zM9 6h6v2h-6zM17 6h4v2h-4zM3 8h4v2h-4zM9 8h6v2h-6zM17 8h4v2h-4zM7 12h10v2h-10zM1 14h4v2h-4zM7 14h10v2h-10zM19 14h4v2h-4zM1 16h4v2h-4zM7 16h10v2h-10zM19 16h4v2h-4zM1 18h4v2h-4zM7 18h10v2h-10zM19 18h4v2h-4z"],[["Favorite"],"M5 4h4v2h-4zM15 4h4v2h-4zM3 6h8v2h-8zM13 6h8v2h-8zM3 8h18v2h-18zM3 10h18v2h-18zM5 12h14v2h-14zM7 14h10v2h-10zM9 16h6v2h-6zM11 18h2v2h-2z"],[["HelpOutline"],"M7 3h10v2h-10zM5 5h2v2h-2zM17 5h2v2h-2zM3 7h2v2h-2zM9 7h4v2h-4zM19 7h2v2h-2zM3 9h2v2h-2zM13 9h2v2h-2zM19 9h2v2h-2zM3 11h2v2h-2zM11 11h2v2h-2zM19 11h2v2h-2zM3 13h2v2h-2zM19 13h2v2h-2zM3 15h2v2h-2zM11 15h2v2h-2zM19 15h2v2h-2zM5 17h2v2h-2zM17 17h2v2h-2zM7 19h10v2h-10z"],[["Home"],"M11 1h2v2h-2zM9 3h6v2h-6zM7 5h10v2h-10zM5 7h14v2h-14zM3 9h18v2h-18zM1 11h22v2h-22zM3 13h18v2h-18zM3 15h6v2h-6zM15 15h6v2h-6zM3 17h6v2h-6zM11 17h2v2h-2zM15 17h6v2h-6zM3 19h6v2h-6zM15 19h6v2h-6zM3 21h6v2h-6zM15 21h6v2h-6z"],[["Photo","PhotoAlbum"],"M1 3h22v2h-22zM1 5h2v2h-2zM21 5h2v2h-2zM1 7h2v2h-2zM15 7h4v2h-4zM21 7h2v2h-2zM1 9h2v2h-2zM15 9h4v2h-4zM21 9h2v2h-2zM1 11h2v2h-2zM7 11h2v2h-2zM21 11h2v2h-2zM1 13h2v2h-2zM5 13h6v2h-6zM17 13h2v2h-2zM21 13h2v2h-2zM1 15h12v2h-12zM15 15h8v2h-8zM1 17h22v2h-22zM1 19h22v2h-22z"],[["Info"],"M7 3h10v2h-10zM5 5h2v2h-2zM17 5h2v2h-2zM3 7h2v2h-2zM11 7h2v2h-2zM19 7h2v2h-2zM3 9h2v2h-2zM19 9h2v2h-2zM3 11h2v2h-2zM11 11h2v2h-2zM19 11h2v2h-2zM3 13h2v2h-2zM11 13h2v2h-2zM19 13h2v2h-2zM3 15h2v2h-2zM11 15h2v2h-2zM19 15h2v2h-2zM5 17h2v2h-2zM17 17h2v2h-2zM7 19h10v2h-10z"],[["ChevronLeft","NavigateBefore"],"M13 3h2v2h-2zM11 5h4v2h-4zM9 7h6v2h-6zM7 9h8v2h-8zM5 11h10v2h-10zM7 13h8v2h-8zM9 15h6v2h-6zM11 17h4v2h-4zM13 19h2v2h-2z"],[["ViewList"],"M3 4h4v2h-4zM9 4h12v2h-12zM3 6h4v2h-4zM9 6h12v2h-12zM3 10h4v2h-4zM9 10h12v2h-12zM3 12h4v2h-4zM9 12h12v2h-12zM3 16h4v2h-4zM9 16h12v2h-12zM3 18h4v2h-4zM9 18h12v2h-12z"],[["Logout"],"M1 3h12v2h-12zM1 5h2v2h-2zM1 7h2v2h-2zM15 7h2v2h-2zM1 9h2v2h-2zM15 9h4v2h-4zM1 11h2v2h-2zM9 11h12v2h-12zM1 13h2v2h-2zM15 13h4v2h-4zM1 15h2v2h-2zM15 15h2v2h-2zM1 17h2v2h-2zM1 19h12v2h-12z"],[["Menu"],"M1 2h22v2h-22zM1 4h22v2h-22zM1 10h22v2h-22zM1 12h22v2h-22zM1 18h22v2h-22zM1 20h22v2h-22z"],[["MoreVert"],"M10 2h4v2h-4zM10 4h4v2h-4zM10 10h4v2h-4zM10 12h4v2h-4zM10 18h4v2h-4zM10 20h4v2h-4z"],[["Movie","Theaters","VideoLibrary"],"M3 3h18v2h-18zM3 5h2v2h-2zM7 5h2v2h-2zM11 5h2v2h-2zM15 5h2v2h-2zM19 5h2v2h-2zM3 7h18v2h-18zM3 9h2v2h-2zM9 9h2v2h-2zM19 9h2v2h-2zM3 11h2v2h-2zM9 11h6v2h-6zM19 11h2v2h-2zM3 13h2v2h-2zM9 13h2v2h-2zM19 13h2v2h-2zM3 15h18v2h-18zM3 17h2v2h-2zM7 17h2v2h-2zM11 17h2v2h-2zM15 17h2v2h-2zM19 17h2v2h-2zM3 19h18v2h-18z"],[["MusicNote"],"M8 4h14v2h-14zM8 6h14v2h-14zM8 8h2v2h-2zM20 8h2v2h-2zM8 10h2v2h-2zM20 10h2v2h-2zM8 12h2v2h-2zM20 12h2v2h-2zM4 14h6v2h-6zM16 14h6v2h-6zM2 16h8v2h-8zM14 16h8v2h-8zM4 18h4v2h-4zM16 18h4v2h-4z"],[["Person","AccountCircle"],"M9 3h6v2h-6zM7 5h10v2h-10zM7 7h10v2h-10zM7 9h10v2h-10zM9 11h6v2h-6zM5 15h14v2h-14zM3 17h18v2h-18zM3 19h18v2h-18z"],[["GroupAdd","PersonAdd"],"M3 3h6v2h-6zM15 3h2v2h-2zM1 5h10v2h-10zM15 5h2v2h-2zM1 7h10v2h-10zM13 7h6v2h-6zM1 9h10v2h-10zM15 9h2v2h-2zM3 11h6v2h-6zM15 11h2v2h-2zM1 15h14v2h-14zM1 17h16v2h-16zM1 19h16v2h-16z"],[["PhonelinkLock"],"M3 2h12v2h-12zM3 4h2v2h-2zM13 4h2v2h-2zM3 6h2v2h-2zM13 6h2v2h-2zM3 8h2v2h-2zM11 8h6v2h-6zM3 10h2v2h-2zM11 10h2v2h-2zM15 10h2v2h-2zM3 12h2v2h-2zM9 12h10v2h-10zM3 14h2v2h-2zM9 14h10v2h-10zM3 16h2v2h-2zM9 16h10v2h-10zM3 18h2v2h-2zM13 18h2v2h-2zM3 20h12v2h-12z"],[["PlayArrow"],"M3 3h4v2h-4zM3 5h8v2h-8zM3 7h12v2h-12zM3 9h16v2h-16zM3 11h18v2h-18zM3 13h16v2h-16zM3 15h12v2h-12zM3 17h8v2h-8zM3 19h4v2h-4z"],[["Queue"],"M1 5h14v2h-14zM1 9h14v2h-14zM17 9h2v2h-2zM17 11h4v2h-4zM1 13h8v2h-8zM17 13h6v2h-6zM17 15h4v2h-4zM1 17h8v2h-8zM17 17h2v2h-2z"],[["SettingsRemote"],"M7 2h10v2h-10zM7 4h2v2h-2zM11 4h2v2h-2zM15 4h2v2h-2zM7 6h2v2h-2zM15 6h2v2h-2zM7 8h4v2h-4zM13 8h4v2h-4zM7 10h2v2h-2zM15 10h2v2h-2zM7 12h2v2h-2zM11 12h2v2h-2zM15 12h2v2h-2zM7 14h2v2h-2zM15 14h2v2h-2zM7 16h2v2h-2zM11 16h2v2h-2zM15 16h2v2h-2zM7 18h2v2h-2zM15 18h2v2h-2zM7 20h10v2h-10z"],[["Refresh"],"M5 3h2v2h-2zM3 5h4v2h-4zM1 7h18v2h-18zM3 9h4v2h-4zM19 9h2v2h-2zM5 11h2v2h-2zM21 11h2v2h-2zM21 13h2v2h-2zM1 15h2v2h-2zM21 15h2v2h-2zM3 17h2v2h-2zM19 17h2v2h-2zM5 19h14v2h-14z"],[["ChevronRight","NavigateNext"],"M9 3h2v2h-2zM9 5h4v2h-4zM9 7h6v2h-6zM9 9h8v2h-8zM9 11h10v2h-10zM9 13h8v2h-8zM9 15h6v2h-6zM9 17h4v2h-4zM9 19h2v2h-2z"],[["Search"],"M5 1h10v2h-10zM3 3h2v2h-2zM15 3h2v2h-2zM1 5h2v2h-2zM17 5h2v2h-2zM1 7h2v2h-2zM17 7h2v2h-2zM1 9h2v2h-2zM17 9h2v2h-2zM1 11h2v2h-2zM17 11h2v2h-2zM3 13h2v2h-2zM15 13h2v2h-2zM5 15h14v2h-14zM17 17h4v2h-4zM19 19h4v2h-4zM21 21h2v2h-2z"],[["Settings","Tune"],"M7 6h2v2h-2zM3 8h10v2h-10zM15 8h6v2h-6zM7 10h2v2h-2zM15 12h2v2h-2zM3 14h6v2h-6zM11 14h10v2h-10zM15 16h2v2h-2z"],[["Shuffle"],"M17 2h2v2h-2zM1 4h4v2h-4zM19 4h4v2h-4zM5 6h2v2h-2zM13 6h10v2h-10zM7 8h2v2h-2zM11 8h2v2h-2zM19 8h4v2h-4zM9 10h2v2h-2zM17 10h2v2h-2zM7 12h2v2h-2zM11 12h2v2h-2zM17 12h2v2h-2zM5 14h2v2h-2zM13 14h2v2h-2zM19 14h4v2h-4zM1 16h4v2h-4zM13 16h10v2h-10zM19 18h4v2h-4zM17 20h2v2h-2z"],[["Sort"],"M7 3h2v2h-2zM5 5h6v2h-6zM13 5h8v2h-8zM3 7h2v2h-2zM7 7h2v2h-2zM11 7h2v2h-2zM7 9h2v2h-2zM13 9h8v2h-8zM7 11h2v2h-2zM7 13h2v2h-2zM13 13h6v2h-6zM7 15h2v2h-2zM7 17h2v2h-2zM13 17h4v2h-4zM7 19h2v2h-2z"],[["Star"],"M11 3h2v2h-2zM11 5h2v2h-2zM9 7h6v2h-6zM1 9h22v2h-22zM3 11h18v2h-18zM5 13h14v2h-14zM7 15h10v2h-10zM5 17h6v2h-6zM13 17h6v2h-6zM5 19h2v2h-2zM17 19h2v2h-2z"],[["Tv","LiveTv"],"M7 5h2v2h-2zM15 5h2v2h-2zM9 7h2v2h-2zM13 7h2v2h-2zM3 9h18v2h-18zM3 11h2v2h-2zM15 11h2v2h-2zM19 11h2v2h-2zM3 13h2v2h-2zM15 13h6v2h-6zM3 15h2v2h-2zM15 15h2v2h-2zM19 15h2v2h-2zM3 17h18v2h-18z"],[["ExpandLess"],"M11 7h2v2h-2zM9 9h6v2h-6zM7 11h10v2h-10zM5 13h14v2h-14zM3 15h18v2h-18z"]];
const BIBLIOTECAS={movies:'movies',tvshows:'tvshows',music:'music',musicvideos:'music',books:'books',homevideos:'photos2',photos:'photos2',boxsets:'boxsets',playlists:'playlists',livetv:'tvshows'};
const CLASES=[...new Set([...Object.values(BIBLIOTECAS),'other'])];
function piezas(o){const q=o.suelo==='papel'?'p':'n',m=`${q}-${o.mar}`,p={logo:`nombre-${q}.svg`,barquito:`barquito-${q}.svg`,mini:`mini-${q}.svg`,iconos:'iconos.woff2',surcoq:`surco-${o.mar}.png`,surco:`surco-${o.mar}.${o.movimiento==='quieto'||o.dibujos==='no'?'png':'webp'}`,marq:`mar-${m}.png`};if(o.dibujos==='no')return p;
Object.assign(p,{letras:`letras-${o.suelo}.png`,estrellas:`estrellas-${q}.png`,espumaq:`espuma-${m}.png`,cascoq:`casco-${q}-${o.casco}-${o.vela}.png`,puerta:`puerta-${q}.png`,rio:`rio-${m}.webp`});
for(const k of CLASES){for(const z of['isla','islaluz','filo'])p[`${z}-${k}`]=`${z}-${m}-${k}.png`;for(const z of['signo','signoluz'])p[`${z}-${k}`]=`${z}-${q}-${k}.png`}
const f=o.movimiento==='quieto'?'png':'webp';Object.assign(p,{mar:`mar-${m}.${f}`,espuma:`espuma-${m}.${f}`,casco:`casco-${q}-${o.casco}-${o.vela}.${f}`});return p}

function tema(o,a){const S={...SUELOS[o.suelo]},M=MARES[o.mar],papel=o.suelo==='papel',alto=o.contraste==='alto',dib=o.dibujos!=='no';if(alto){S.s=S.t;S.l=S.b=papel?'#12162a':'#d5d8e2'}
const P=papel?TINTA[o.mar]:'#ffd83d',PT=papel?'#ffffff':'#14120a',W=papel?M[1]:M[2],R={suaves:12,redondas:22,rectas:0}[o.esquinas],r=n=>`${Math.round(R*n)}px`,G=o.letra==='grande'?1.18:1,e=n=>`${+(n*G).toFixed(3)}rem`,ej=n=>`${+(n*G).toFixed(3)}em`;
const nombre=JSON.stringify(((o.nombre||'').trim()||'Cine en casa.')).replace(/</g,''),usadas=new Set(),u=k=>(usadas.add(k),`var(--o-${k})`),vivo=dib&&o.movimiento!=='quieto',nitido='image-rendering:-webkit-optimize-contrast;image-rendering:crisp-edges;image-rendering:pixelated';
const punteado=`repeating-linear-gradient(90deg,${S.b} 0,${S.b} 2px,transparent 2px,transparent 8px)`;
// Un mar a escala k, con la primera cresta 32k por debajo de su borde. El barco va siempre a la misma distancia
// de la derecha en los tres dibujos: asi el casco y la ola que lo levanta son del mismo instante.
const agua=(k,d)=>`background-repeat:no-repeat,repeat-x;background-size:${640*k}px ${232*k}px,${1536*k}px ${232*k}px;background-position:right ${d}px top,right ${d-440*k}px top`;
const barco=(k,d,y)=>`background-repeat:repeat,no-repeat,repeat-x;background-size:${128*k}px ${128*k}px,${640*k}px ${416*k}px,${1536*k}px ${400*k}px;background-position:0 0,right ${d}px top ${y-344*k}px,left top`;
const olas=(k,d)=>`background-repeat:repeat-x;background-size:${1536*k}px ${232*k}px;background-position:${d}px 0`;
// El inicio, por aparatos: escala, distancia a la derecha y altura del horizonte.
const inicio=(n,q,k,d,y,isla)=>`${q}.homeSectionsContainer{${barco(k,d,y)}}
${q}.homeSectionsContainer::after{top:${y-32*k}px;height:${232*k}px;${agua(k,d)}}
${q}.homeSectionsContainer{${llega(`odiseus-b${n}`)}}
${q}.homeSectionsContainer::after{${llega(`odiseus-e${n}`)}}
${clave(`odiseus-b${n}`,`0 0,right 100vw top ${y-344*k}px,left top`)}${clave(`odiseus-e${n}`,`right 100vw top,right ${d-440*k}px top`)}
${q}.homeSectionsContainer::before{height:${y-Math.round(256*isla)+Math.round(42*isla)}px}
${q}.homeSectionsContainer .card[data-type=CollectionFolder] .cardScalable{height:${Math.round(256*isla)}px!important}
${q}.homeSectionsContainer .card[data-type=CollectionFolder] .cardImageContainer{background-size:${128*isla}px ${128*isla}px,${320*isla}px ${256*isla}px!important;background-position:0 0,center bottom!important;-webkit-mask-size:${320*isla}px ${256*isla}px;mask-size:${320*isla}px ${256*isla}px}
${q}.homeSectionsContainer .card[data-type=CollectionFolder] .cardScalable::before{background-size:${320*isla}px ${256*isla}px,${128*isla}px ${128*isla}px,${320*isla}px ${256*isla}px;-webkit-mask-size:${320*isla}px ${256*isla}px;mask-size:${320*isla}px ${256*isla}px}
${q}.homeSectionsContainer .card[data-type=CollectionFolder] .cardScalable::after{background-size:${320*isla}px ${256*isla}px}
${q}.homeSectionsContainer .card[data-type=CollectionFolder] .cardBox::after{top:${Math.round(228*isla+34*k)}px;height:${Math.round(110*isla)}px;background-size:${320*isla}px ${256*isla}px}
${q}.homeSectionsContainer .card[data-type=CollectionFolder] .cardText{margin-top:${Math.round(82*isla+34*k-8)}px!important}
${q}.homeSectionsContainer>.section0{margin-bottom:${Math.round(34*k)}px!important}`;
const isla=(z,s='')=>`.homeSectionsContainer .card[data-type=CollectionFolder]${s} .cardScalable${z}`,reflejo=(z,s)=>`.homeSectionsContainer .card[data-type=CollectionFolder]${s} .cardBox::after`;
const franjas='linear-gradient(90deg,transparent 6%,#000 26%,#000 74%,transparent 94%),linear-gradient(transparent 5%,#000 60%),repeating-linear-gradient(#000 0 16%,transparent 16% 24%)';
// La barra: el mar es la fila de arriba del dibujo, pegado al barco; la ola con el barco, la de abajo.
const surco=k=>`height:${44*k}px!important;background:${u('surco')} right 0/${768*k}px ${116*k}px repeat-x!important;${nitido}`,ola=k=>`content:"";position:absolute;right:${-112*k}px;top:${-28*k}px;width:${132*k}px;height:${72*k}px;background:${u('surco')} 0 ${-44*k}px/${768*k}px ${116*k}px no-repeat;pointer-events:none;${nitido}`;
const llega=n=>vivo?`-webkit-animation:${n} 1.32s cubic-bezier(.65,0,.35,1) both;animation:${n} 1.32s cubic-bezier(.65,0,.35,1) both`:'',clave=(n,p)=>vivo?`@-webkit-keyframes ${n}{from{background-position:${p}}}@keyframes ${n}{from{background-position:${p}}}`:'';
const casa='body:has(#indexPage:not(.hide))';
const marca=papel?S.f:'#07080c';
const css=`/* Odiseus para Jellyfin. Opciones: ${Object.keys(OPCIONES).map(k=>`${k}=${o[k]}`).join(', ')} */
@font-face{font-family:"Host Grotesk";src:url(data:font/woff2;base64,${LETRA}) format("woff2");font-weight:300 800;font-display:swap}
:root,[data-theme],body{
--jf-palette-background-default:${S.f}!important;--jf-palette-background-defaultImage:none!important;--jf-palette-background-paper:${S.c}!important;--jf-palette-background-paperChannel:${canal(S.c).join(' ')}!important;
--jf-palette-primary-main:${P}!important;--jf-palette-primary-mainChannel:${canal(P).join(' ')}!important;--jf-palette-primary-dark:${P}!important;--jf-palette-primary-light:${P}!important;--jf-palette-primary-contrastText:${PT}!important;
--jf-palette-secondary-main:${papel?'#b0301c':'#ff8a75'}!important;--jf-palette-secondary-contrastText:${PT}!important;
--jf-palette-text-primary:${S.t}!important;--jf-palette-text-secondary:${S.s}!important;--jf-palette-divider:${S.l}!important;
--jf-palette-AppBar-defaultBg:${S.f}!important;--jf-palette-AppBar-transparentBg:${rgba(S.f,.72)}!important;--jf-palette-AppBar-gradient:none!important;
--jf-palette-FilledInput-bg:${S.c}!important;--jf-palette-FilledInput-borderColor:${S.b}!important;--jf-palette-Button-inheritContainedBg:${S.o}!important;--jf-palette-Button-inheritContainedHoverBg:${S.l}!important;
--jf-palette-SnackbarContent-bg:${S.t}!important;--jf-palette-SnackbarContent-color:${S.f}!important;--jf-card-borderRadius:${r(1)}!important}

/* La letra y el fondo */
@font-face{font-family:"Odiseus Iconos";src:url(${a.iconos.replace('data:image/','data:font/')}) format("woff2")}
.material-icons{font-family:"Odiseus Iconos","Material Icons"!important}
${BOTONES.map(([b,d])=>{const m=`url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'%3E%3Cpath d='${d}'/%3E%3C/svg%3E") center/contain no-repeat`,q=b.map(k=>`svg[data-testid=${k}Icon]`);return`${q}{background:currentColor;-webkit-mask:${m};mask:${m}}${q.map(k=>k+'>*')}{opacity:0}`}).join('\n')}
html,body,button,input,select,textarea,h1,h2,h3,.MuiTypography-root,.MuiButton-root,.MuiMenuItem-root,.MuiInputBase-root{font-family:"Host Grotesk","Noto Sans",system-ui,sans-serif!important}
html,.backgroundContainer,.dialog,.preload,.nowPlayingPlaylist{background-color:${S.f}!important;background-image:none!important;color:${S.s}}
.backgroundContainer.withBackdrop{background-color:${rgba(S.f,papel?.9:.82)}!important}
${G!==1?'.layout-desktop body,.layout-mobile body,.layout-tv body{font-size:112%}':''}
h1,h2,h3,.itemName,.sectionTitle,.cardText-first,.listItemBodyText:first-child{color:${S.t}!important}
.sectionTitle{font-size:${ej(1.75)}!important;font-weight:600!important;letter-spacing:-.03em;line-height:1.15}
.sectionTitle a,a.sectionTitleTextButton,.sectionTitleTextButton{color:${S.t}!important}
.material-icons.chevron_right{color:${P}}
.sectionTitle .chevron_right,.sectionTitleTextButton .chevron_right{margin-left:.25em}

/* La barra de arriba: el logotipo, una linea de puntos y un barco debajo de donde se esta */
.skinHeader,.skinHeader-withBackground,.skinHeader.semiTransparent{background:${S.f}!important;color:${S.t}!important;box-shadow:none!important}
.skinHeader.semiTransparent,.layout-tv .skinHeader.semiTransparent{background:transparent!important}
.MuiAppBar-root{background:${S.f}!important;color:${S.t}!important;box-shadow:none!important}
.MuiAppBar-root .MuiStack-root>.MuiButton-root{letter-spacing:0;text-transform:none;font-weight:400;font-size:1rem!important;color:${S.s}!important;background:none!important;overflow:visible;border-radius:0;padding:0 15px 9px!important;min-height:52px;white-space:nowrap;transition:color .2s!important}
.MuiAppBar-root .MuiStack-root>.MuiButton-root:hover,${casa} .MuiAppBar-root .MuiStack-root>.MuiButton-root:first-child,.MuiAppBar-root .MuiStack-root>.MuiButton-textPrimary{color:${S.t}!important}
.MuiAppBar-root .MuiStack-root>.MuiButton-root:not(:first-child) .MuiButton-startIcon{display:none}
.MuiAppBar-root .MuiStack-root>.MuiButton-root:first-child{font-size:0!important;padding-left:0!important}
.MuiAppBar-root .MuiStack-root>.MuiButton-root:first-child::after{content:"Inicio";font-size:1rem}
.MuiAppBar-root .MuiStack-root>.MuiButton-root:first-child .MuiButton-startIcon{margin:0 51px -9px 0!important}
.MuiAppBar-root .MuiButton-startIcon>img{content:${u('logo')};width:149px!important;height:25px!important;max-width:none!important;object-fit:contain;object-position:left center}
/* El barquito navega hasta donde estas, por la misma linea de puntos y al mismo paso que en el panel */
.MuiAppBar-root .MuiStack-root:has(>.MuiButton-root){position:relative}
.MuiAppBar-root .MuiStack-root:has(>.MuiButton-root)::before{content:"";position:absolute;left:200px;right:15px;bottom:5px;height:3px;background:repeating-linear-gradient(90deg,${papel?S.b:S.f==='#07080c'?'#33406f':S.b} 0 3px,transparent 3px 9px);pointer-events:none}
.MuiAppBar-root .MuiStack-root>.MuiButton-textPrimary:not(:first-child),${casa} .MuiAppBar-root .MuiStack-root>.MuiButton-root:first-child::after,.emby-tab-button-active{anchor-name:--odiseus-aqui}
.MuiAppBar-root .MuiStack-root:has(>.MuiButton-textPrimary)::after,${casa} .MuiAppBar-root .MuiStack-root:has(>.MuiButton-root)::after,.emby-tabs-slider::after{content:"";position:absolute;z-index:1;bottom:0;left:calc(anchor(--odiseus-aqui center) - 15px);width:30px;height:24px;background:${S.f} ${u('barquito')} center 1px/24px 21px no-repeat;pointer-events:none;${vivo||!dib&&o.movimiento!=='quieto'?'transition:left .95s cubic-bezier(.6,0,.2,1)':''}}
body:has(#loginPage:not(.hide)) .MuiAppBar-root .MuiStack-root::before,body:has(#loginPage:not(.hide)) .MuiAppBar-root .MuiStack-root>.MuiButton-root:first-child::after{display:none}
@supports not (anchor-name:--a){.MuiAppBar-root .MuiStack-root:has(>.MuiButton-root)::after,.emby-tabs-slider::after{display:none!important}
.emby-tab-button-active{background:${u('barquito')} center bottom 4px/24px 22px no-repeat!important}
.MuiAppBar-root .MuiStack-root>.MuiButton-textPrimary:not(:first-child)::after{content:"";position:absolute;left:50%;bottom:3px;width:30px;height:24px;margin-left:-15px;background:${S.f} ${u('barquito')} center/24px 22px no-repeat}}
.layout-mobile .MuiAppBar-root>.MuiToolbar-root:first-child{background:none}
.layout-mobile .MuiAppBar-root>.MuiToolbar-root:first-child:not(:has(.MuiButton-startIcon>img)){background:${u('logo')} 60px center/119px 20px no-repeat}
.MuiAppBar-root .MuiTypography-h2{font-size:1.9rem!important;font-weight:600!important;letter-spacing:-.045em}
.MuiButtonBase-root.Mui-disabled:not(.MuiButton-contained){color:${S.b}!important}
.MuiChip-root{background:none!important;color:${S.s}!important;font-weight:600}
.emby-tab-button{color:${S.s}!important;font-weight:600}
.emby-tab-button-active,.emby-tab-button:hover{color:${S.t}!important}
.emby-tabs-slider{position:relative}
.pageTitleWithDefaultLogo{background:${u('logo')} left center/contain no-repeat!important;width:210px!important;height:46px!important}
.MuiAvatar-root{background:${W}!important;color:#fff!important}
.mainDrawer,.MuiDrawer-paper{background:${S.f}!important;color:${S.t}!important;border-right:1px solid ${S.l}!important}
.navMenuOption,.MuiDrawer-paper .MuiListItemText-primary{font-size:1.2rem!important;font-weight:600!important;letter-spacing:-.02em}
.navMenuOption:hover,.navMenuOption-selected,.MuiDrawer-paper .Mui-selected{background:none!important;color:${P}!important}
.mdl-spinner__layer,.MuiCircularProgress-root{border-color:${P}!important;color:${P}!important}

/* Inicio: el nombre, el barco del panel y cada biblioteca en su isla */
.homeSectionsContainer{position:relative;z-index:0;${dib?`background-image:${u('letras')},${u('casco')},${u('estrellas')};${nitido}`:''}}
.homeSectionsContainer::before{content:${nombre};display:block;box-sizing:border-box;overflow:hidden;padding:26px 3.3% ${dib?0:28}px;max-width:62%;color:${S.t};font-size:${e(5.4)};font-weight:600;letter-spacing:-.055em;line-height:.95}
.layout-mobile .homeSectionsContainer::before{font-size:${e(3.5)};padding:18px 5% 0;max-width:80%}
.layout-tv .homeSectionsContainer::before{font-size:${e(4.6)};padding-top:0}
${dib?`.homeSectionsContainer::after{content:"";position:absolute;left:0;right:0;z-index:1;pointer-events:none;background-image:${u('espuma')},${u('mar')};${nitido}}
.homeSectionsContainer>.section0>h2,.homeSectionsContainer>.section0>.sectionTitleContainer,.homeSectionsContainer>.section0>.padded-right{display:none!important}
.homeSectionsContainer>.section0>div{padding-top:0!important;padding-bottom:0!important}
.homeSectionsContainer>.section0 .itemsContainer{transform:none!important;will-change:auto!important}
.homeSectionsContainer>.verticalSection:not(.section0){position:relative;z-index:2}
.homeSectionsContainer .card[data-type=CollectionFolder],.homeSectionsContainer .card[data-type=CollectionFolder] .cardBox{contain:none!important;will-change:auto!important;-webkit-animation:none!important;animation:none!important;z-index:auto!important;opacity:1!important}
.homeSectionsContainer .card[data-type=CollectionFolder]{flex:0 1 300px!important;width:auto!important;min-width:0;position:static!important}
.layout-tv .homeSectionsContainer .card[data-type=CollectionFolder]{flex-basis:400px!important}
.layout-mobile .homeSectionsContainer .card[data-type=CollectionFolder]{flex:0 0 112px!important}
.homeSectionsContainer .card[data-type=CollectionFolder] .cardBox{transform:none!important;margin:0!important;padding:0!important}
.homeSectionsContainer .card[data-type=CollectionFolder] .cardScalable{border-radius:0!important;overflow:visible!important;box-shadow:none!important;background:none!important}
${isla(' .cardImageContainer')}{position:absolute!important;left:0;right:0;top:0;bottom:0;background-image:${u('letras')},${u('isla-other')}!important;background-repeat:repeat,no-repeat!important;-webkit-mask:${u('isla-other')} center bottom/contain no-repeat;mask:${u('isla-other')} center bottom/contain no-repeat;border-radius:0!important;${nitido}}
${Object.keys(BIBLIOTECAS).map(k=>`${isla(' .cardImageContainer',`[data-collectiontype=${k}]`)}{background-image:${u('letras')},${u('isla-'+BIBLIOTECAS[k])}!important;-webkit-mask-image:${u('isla-'+BIBLIOTECAS[k])};mask-image:${u('isla-'+BIBLIOTECAS[k])}}`).join('\n')}
.homeSectionsContainer .card[data-type=CollectionFolder] .cardPadder,.homeSectionsContainer .card[data-type=CollectionFolder] .blurhash-canvas,.homeSectionsContainer .card[data-type=CollectionFolder] .cardOverlayContainer{display:none!important}
.homeSectionsContainer .card[data-type=CollectionFolder] .cardText{position:relative;z-index:3;text-align:center!important;padding:0!important;font-size:${ej(1.3)};overflow:visible}
.homeSectionsContainer .card[data-type=CollectionFolder] .cardText bdi{display:inline-block;padding:.1em .3em;text-shadow:0 0 5px ${S.f},0 0 5px ${S.f},0 0 9px ${S.f}}
.homeSectionsContainer .card[data-type=CollectionFolder] .cardText-first{border-top:3px solid transparent!important}
/* La que miras: mas clara, con su filo de cuadros, su simbolo encendido y una raya sobre el nombre. Como en Servicios */
${isla('::before')}{content:"";position:absolute;left:0;right:0;top:0;bottom:0;opacity:0;pointer-events:none;background-repeat:no-repeat,repeat,no-repeat;background-position:center bottom,0 0,center bottom;-webkit-mask-position:center bottom;mask-position:center bottom;-webkit-mask-repeat:no-repeat;mask-repeat:no-repeat;${nitido}}
${isla('::after')}{content:"";position:absolute;left:0;right:0;top:0;bottom:0;pointer-events:none;background-repeat:no-repeat;background-position:center bottom;${nitido}${vivo?`;-webkit-animation:odiseus-flota ${o.movimiento==='tranquilo'?12:4.83}s steps(1,end) infinite;animation:odiseus-flota ${o.movimiento==='tranquilo'?12:4.83}s steps(1,end) infinite`:''}}
${[['other',''],...Object.entries(BIBLIOTECAS).map(([k,v])=>[v,`[data-collectiontype=${k}]`])].map(([v,s])=>`${isla('::before',s)}{background-image:${u('filo-'+v)},${u('letras')},${u('islaluz-'+v)};-webkit-mask-image:${u('filo-'+v)},${u('islaluz-'+v)};mask-image:${u('filo-'+v)},${u('islaluz-'+v)}}
${isla('::after',s)}{background-image:${u('signo-'+v)}}
${isla('::after',s+':hover')},${isla('::after',s+':focus')}{background-image:${u('signoluz-'+v)}}`).join('\n')}
${isla('::before',':hover')},${isla('::before',':focus')}{opacity:1}
.homeSectionsContainer .card[data-type=CollectionFolder]:hover .cardText-first,.homeSectionsContainer .card[data-type=CollectionFolder]:focus .cardText-first{border-top-color:${P}!important}
.layout-tv .homeSectionsContainer .card[data-type=CollectionFolder]:focus .cardText-first{color:${S.t}!important}
${papel?'':`.homeSectionsContainer .card[data-type=CollectionFolder] .cardBox{position:relative}
${reflejo('other','')}{content:"";position:absolute;z-index:2;left:0;right:0;pointer-events:none;mix-blend-mode:color;transform:scaleY(-1);background:${u('isla-other')} center bottom/contain no-repeat;-webkit-mask:${franjas};mask:${franjas};-webkit-mask-composite:source-in,source-in;mask-composite:intersect}
${Object.keys(BIBLIOTECAS).map(k=>`${reflejo(0,`[data-collectiontype=${k}]`)}{background-image:${u('isla-'+BIBLIOTECAS[k])}}`).join('\n')}`}
${vivo?'@-webkit-keyframes odiseus-flota{0%,34.4%,84.4%{-webkit-transform:none}15.6%{-webkit-transform:translateY(3.125%)}65.6%{-webkit-transform:translateY(-3.125%)}}@keyframes odiseus-flota{0%,34.4%,84.4%{transform:none}15.6%{transform:translateY(3.125%)}65.6%{transform:translateY(-3.125%)}}':''}
.layout-tv .homeSectionsContainer .card[data-type=CollectionFolder]:focus .cardBox{transform:none!important}
.layout-tv .homeSectionsContainer .card[data-type=CollectionFolder]:focus .cardBox .cardScalable{box-shadow:none!important;border:0!important}
${inicio('pc','.layout-desktop ',1,70,376,.875)}
${inicio('tele','.layout-tv ',1.5,110,470,1.125)}
.layout-tv .homeSectionsContainer>.section0{margin-bottom:96px!important}
${inicio('movil','.layout-mobile ',.4,-46,290,.4375)}
.layout-mobile .homeSectionsContainer>.section0{margin-bottom:18px!important}`:''}

/* Las tarjetas */
.cardScalable,.cardContent,.cardImageContainer,.cardOverlayContainer,.cardPadder,.listItemImage,.blurhash-canvas{border-radius:${r(1)}!important}
.cardBox:not(.visualCardBox) .cardScalable{box-shadow:none!important;overflow:hidden}
.cardText{text-align:left!important;padding-left:2px!important}
.cardText-first{font-weight:600;letter-spacing:-.01em}
.cardText-secondary,.cardText:not(.cardText-first){color:${S.s}!important}
.cardText a,.cardText button{color:inherit!important}
.defaultCardBackground1{background-color:${papel?'#dcd3f3':'#4d2a8c'}!important}.defaultCardBackground2{background-color:${papel?'#f5d0c4':'#8f2a18'}!important}.defaultCardBackground3{background-color:${papel?'#c9e6de':'#0d5a50'}!important}.defaultCardBackground4{background-color:${papel?'#c9e2ee':'#155a78'}!important}.defaultCardBackground5{background-color:${papel?'#f0dfbd':'#80500f'}!important}
.cardOverlayButton,.cardOverlayFab-primary{border-radius:${r(.8)}!important}
.cardText-first{border-top:3px solid transparent}
.card-hoverable:hover .cardImageContainer{opacity:.88}
.card-hoverable:hover .cardText-first,.card:focus .cardText-first{border-top-color:${P}}
.cardOverlayFab-primary{background:${P}!important;color:${PT}!important}
.countIndicator,.playedIndicator{background:${P}!important;color:${PT}!important;border-radius:${r(.6)}!important;font-weight:700}
/* Lo visto se cuenta como una travesia: el agua navegada, el barco donde te quedaste y una ola que se adelanta y se retira */
.innerCardFooter.fullInnerCardFooter{background:none!important}
.itemProgressBar,.itemLinearProgress.MuiLinearProgress-root{height:80px!important;background:linear-gradient(rgba(4,5,9,0),rgba(4,5,9,.66))!important;border-radius:0!important;overflow:visible!important}
.itemLinearProgress.MuiLinearProgress-root{position:absolute!important;left:0;right:0;bottom:0;width:auto!important}
.itemProgressBarForeground,.itemLinearProgress .MuiLinearProgress-bar{${surco(1)};box-sizing:border-box;min-width:14px;overflow:visible}
.itemProgressBarForeground{position:relative;top:36px}
.itemLinearProgress .MuiLinearProgress-bar{top:36px!important;bottom:auto!important;border-radius:0!important}
.itemProgressBarForeground::after,.itemLinearProgress .MuiLinearProgress-bar::after{${ola(1)}}

/* El mando de la tele y el teclado: siempre se ve donde estas */
.layout-tv .card:focus .cardBox{transform:scale(1.05)!important}
.card:focus .cardScalable,.layout-tv .card:focus .cardBox.cardBox-focustransform .cardScalable{box-shadow:0 0 0 5px ${P}!important;border-color:${P}!important}
.card.show-focus:not(.show-animation) .cardBox.visualCardBox,.card.show-focus:not(.show-animation) .cardBox:not(.visualCardBox) .cardScalable{border:0!important}
.layout-tv .card:focus .cardText-first{color:${P}!important}
.emby-button:focus-visible,.paper-icon-button-light:focus-visible,.emby-input:focus-visible,.MuiButtonBase-root:focus-visible,.listItem:focus-visible{outline:3px solid ${P}!important;outline-offset:2px}
.layout-tv .emby-button.show-focus:focus,.layout-tv .paper-icon-button-light.show-focus:focus{background:${P}!important;color:${PT}!important;transform:none!important}
.layout-tv .listItem:focus{background:${S.o}!important;box-shadow:inset 6px 0 0 ${P}}

/* La ficha: la imagen llega al horizonte y el cartel navega como una vela */
.layout-desktop .backgroundContainer.withBackdrop,.layout-mobile .backgroundContainer.withBackdrop{background-color:${S.f}!important}
.itemBackdrop{position:relative;overflow:visible!important;background-position:center 25%!important}
.layout-desktop .itemBackdrop{height:58vh!important;min-height:400px}
.layout-mobile .itemBackdrop{height:46vh!important}
.itemBackdrop::before{content:"";position:absolute;left:0;right:0;top:0;bottom:0;background:linear-gradient(${rgba(S.f,0)} 45%,${rgba(S.f,dib?.75:1)}),linear-gradient(90deg,${rgba(S.f,.94)},${rgba(S.f,.55)} 45%,${rgba(S.f,0)} 75%)}
.detailRibbon,.layout-mobile .detailRibbon,.layout-desktop .detailRibbon{background:transparent!important}
.detailPageWrapperContainer,.layout-mobile .detailPageWrapperContainer,.layout-mobile .detailPagePrimaryContainer{background:transparent!important}
.itemDetailPage .itemName.infoText,.itemDetailPage h1.itemName{font-size:${e(4.6)}!important;font-weight:600!important;letter-spacing:-.055em;line-height:.95!important;margin:0 0 .22em!important}
.layout-mobile .itemDetailPage h1.itemName{font-size:${e(2.9)}!important}
.itemDetailPage h3.itemName{font-size:${e(1.5)}!important;font-weight:600!important}
.itemMiscInfo{color:${S.t};font-weight:500;justify-content:flex-start!important}
.itemDetailPage .nameContainer{align-items:flex-start!important;text-align:left!important}
.detailImageContainer .cardScalable,.detailImageContainer .card{border-radius:${r(1)}!important}
.mainDetailButtons{justify-content:flex-start!important}
.mainDetailButtons .detailButton{border-radius:${r(1)}!important;color:${S.t}!important;background:${rgba(S.f,.6)}!important;border:1px solid ${S.b}!important;margin:0 .5em 0 0!important;padding:.6em .75em!important}
.mainDetailButtons .btnPlay:not(.hide),.mainDetailButtons .btnReplay:not(.hide):first-child{background:${P}!important;border-color:${P}!important;color:${PT}!important;padding:.6em 1.3em!important}
.mainDetailButtons .btnPlay{flex-direction:row!important}
.mainDetailButtons .btnPlay .detailButton-content{display:flex;flex-direction:row!important;align-items:center}
.mainDetailButtons .btnPlay::after{content:attr(title);font-weight:600;font-size:1.05em;margin-left:.4em}
.mainDetailButtons .btnPlay .detailButton-icon,.mainDetailButtons .btnPlay .material-icons{color:${PT}!important}
.layout-tv .mainDetailButtons .detailButton:focus{background:${S.t}!important;color:${S.f}!important;box-shadow:0 0 0 5px ${P}!important}
.layout-tv .mainDetailButtons .detailButton:focus .material-icons{color:${S.f}!important}
.layout-desktop .detailRibbon,.layout-tv .detailRibbon{position:absolute!important;z-index:3!important;left:0;right:0;height:auto!important;margin:0!important;display:block!important;padding:0 36% 0 3.3%!important}
.layout-desktop .detailRibbon{bottom:100%;padding-bottom:64px!important}
.layout-desktop .mainDetailButtons,.layout-tv .mainDetailButtons{margin-top:1.3em}
.layout-desktop .detailImageContainer .card{position:absolute!important;z-index:1!important;left:auto!important;right:6%!important;top:auto!important;bottom:100%!important;width:19vw!important;max-width:300px;margin:0 0 -34px!important}
.layout-desktop .detailImageContainer .cardScalable{box-shadow:0 0 0 1px ${S.l}!important}
.layout-desktop .detailPagePrimaryContainer,.layout-tv .detailPagePrimaryContainer{position:relative}
.layout-desktop .detailPagePrimaryContent{padding:${dib?'152px':'40px'} 34% 0 3.3%!important}
.layout-desktop .detailPageSecondaryContainer{padding-left:3.3%!important}
.layout-tv .detailPageSecondaryContainer,.layout-mobile .detailPageSecondaryContainer{padding-left:5%!important}
.layout-desktop .detailPagePrimaryContent .detailSection,.layout-tv .detailPagePrimaryContent .detailSection{margin-top:0!important}
${dib?`.layout-desktop .detailPagePrimaryContainer::before,.layout-tv .detailPagePrimaryContainer::before,.layout-mobile .detailRibbon::before{content:"";position:absolute;z-index:2;left:0;right:0;pointer-events:none;background-image:${u('mar')};${nitido}}
.layout-desktop .detailPagePrimaryContainer::before{top:-32px;height:232px;${olas(1,0)}}
.layout-tv .detailPagePrimaryContainer::before{top:528px;height:290px;${olas(1.25,0)}}
.layout-mobile .detailRibbon::before{top:-16px;height:116px;${olas(.5,0)}}`:''}
.layout-tv .detailPagePrimaryContainer{padding-top:0!important}
.layout-tv .detailRibbon{top:0;padding:120px 40% 0 5%!important}
.layout-tv .detailImageContainer .card{position:absolute!important;z-index:1!important;left:auto!important;right:8%!important;top:0!important;width:400px!important;margin:0!important}
.layout-tv .detailPagePrimaryContent{padding:${dib?'724px':'620px'} 34% 0 5%!important}
.layout-mobile .detailRibbon{margin:0!important;padding:${dib?'84px':'20px'} 5% 0!important;position:relative!important;height:auto!important}
.layout-mobile .infoWrapper{padding:0!important;position:static!important}
.layout-mobile .detailImageContainer .card{position:absolute!important;z-index:1!important;left:auto!important;right:6%!important;top:auto!important;bottom:100%!important;width:31vw!important;margin:0 0 -18px!important}
.layout-mobile .itemMiscInfo{justify-content:flex-start!important;text-align:left!important}
.layout-mobile .mainDetailButtons{margin:1.1em 0 .4em!important}
.tagline{color:${S.t}!important;font-size:${ej(1.25)}!important;font-weight:600;letter-spacing:-.02em}
.overview,.detail-clamp-text{color:${S.t};line-height:1.6;max-width:62em}
.starIcon{color:${papel?'#b06a00':'#ffc94a'}!important}
.mediaInfoOfficialRating{border-color:${S.b}!important;border-radius:${r(.4)}!important}
.button-link{color:${papel?P:M[3]}!important;font-weight:600}

/* Lo que se puede elegir se ve como una caja; lo que no, como texto */
.trackSelections .emby-select[disabled],.trackSelections .detailTrackSelect[disabled]{background:none!important;border:0!important;padding:0!important}
/* Botones, cajas y ajustes */
.raised,.fab{background:transparent!important;border:1px solid ${S.b}!important;color:${S.t}!important;border-radius:${r(1)}!important;font-weight:600!important}
.raised:hover{background:${S.t}!important;color:${S.f}!important}
.button-submit,.raised.button-submit,.button-accent-flat{background:${P}!important;border-color:${P}!important;color:${PT}!important}
.button-submit:hover{background:${P}!important;color:${PT}!important;-webkit-filter:brightness(1.1);filter:brightness(1.1)}
.emby-input,.emby-textarea,.emby-select-withcolor,.emby-select{background:${S.c}!important;border:1px solid ${S.b}!important;color:${S.t}!important;border-radius:${r(.8)}!important;padding:.65em .8em!important}
.emby-input:focus,.emby-textarea:focus,.emby-select-withcolor:focus{border-color:${P}!important}
.inputLabel,.selectLabel,.checkboxLabel{color:${S.s}!important}
.inputLabelFocused,.selectLabelFocused{color:${papel?P:S.t}!important}
.formDialogHeader,.formDialogFooter,.dialog,.actionSheet,.MuiMenu-paper,.MuiDialog-paper,.MuiPopover-paper{background:${S.c}!important;color:${S.t}!important}
.actionSheet,.dialog:not(.dialog-fullscreen),.MuiMenu-paper,.MuiDialog-paper,.MuiPopover-paper{border-radius:${r(1.2)}!important;border:1px solid ${S.l}!important}
.actionSheetMenuItem:hover,.listItem:hover,.MuiMenuItem-root:hover{background:${S.o}!important}
.actionSheetMenuItem{color:${S.t}!important}
.listItem-border{border-color:${S.l}!important}
.alphaPickerButton{color:${S.s}!important}

/* El catalogo: el mar arriba, con el barco, y los carteles debajo */
${dib?`#moviesPage>.MuiBox-root::before,#tvshowsPage>.MuiBox-root::before,#musicPage>.MuiBox-root::before,#homevideosPage>.MuiBox-root::before,#booksPage>.MuiBox-root::before,#mixedPage>.MuiBox-root::before{content:"";${llega('odiseus-llega')};display:block;height:246px;margin-bottom:-54px;pointer-events:none;background-image:${u('espuma')},${u('mar')},${u('letras')},${u('casco')};background-repeat:no-repeat,repeat-x,repeat,no-repeat;background-size:320px 116px,768px 116px,64px 64px,320px 208px;background-position:right 40px top 146px,right -180px top 146px,0 0,right 40px top -10px;${nitido}}
.layout-mobile #moviesPage>.MuiBox-root::before,.layout-mobile #tvshowsPage>.MuiBox-root::before{height:176px;margin-bottom:-30px;background-size:256px 93px,614px 93px,51px 51px,256px 166px;background-position:right 0 top 112px,right -176px top 112px,0 0,right 0 top -13px;${llega('odiseus-llega-m')}}
${clave('odiseus-llega','right 100vw top 146px,right -180px top 146px,0 0,right 100vw top -10px')}${clave('odiseus-llega-m','right 100vw top 112px,right -176px top 112px,0 0,right 100vw top -13px')}`:''}
.alphaPicker-fixed-right .MuiPaper-root{background:none!important}
.alphaPicker-fixed-right .MuiToggleButton-root{border:0!important;color:${S.s}!important;font-weight:600}
.alphaPicker-fixed-right .MuiToggleButton-root:hover{color:${P}!important}

/* La entrada: la puerta redonda del panel, y quien entra a la izquierda */
#loginPage{position:absolute;top:0!important;bottom:auto!important;min-height:100%;box-sizing:border-box;display:block!important;padding:0 0 2rem!important;${dib?`background-image:${u('letras')},${u('puerta')},${u('rio')};background-repeat:repeat,no-repeat,repeat-x;background-size:128px 128px,640px 640px,1536px 640px;background-position:0 0,right 3vw center,center center;${nitido}`:''}}
#loginPage.hide{display:none!important}
#loginPage::before{content:${nombre};display:block;box-sizing:border-box;max-width:52%;color:${S.t};font-weight:600;letter-spacing:-.055em;line-height:.95;font-size:${e(5.4)};padding:88px 0 0 5%}
#loginPage>.padded-left{width:auto;max-width:29rem;margin:1.6rem 0 0 5%!important;padding:0!important}
#loginPage form,#loginPage .readOnlyContent,#loginPage .visualLoginForm{max-width:none!important;width:100%!important;margin:0!important}
#loginPage form .padded-left{padding:0!important;justify-content:flex-start!important}
#loginPage h1.sectionTitle,#loginPage .visualLoginForm h1{font-size:1.25rem!important;letter-spacing:-.01em;font-weight:500!important;text-align:left!important;color:${S.s}!important;margin:0 0 1.1rem!important}
#loginPage .inputContainer{margin-bottom:1.1rem!important}
#loginPage .inputLabel{display:block;margin-bottom:.35rem;font-size:1rem}
#loginPage .emby-input{height:3.4rem;font-size:1.1rem;box-sizing:border-box}
#loginPage form .button-cancel,#loginPage form .btnCancel,#loginPage form .raised:not(.button-submit){background:${S.f}!important}
#loginPage .button-submit{height:3.4rem;font-size:1.15rem;margin:.6rem 0 0!important}
#loginPage #divUsers{justify-content:flex-start!important;margin:0 -8px .6rem!important}
#loginPage #divUsers .card{width:9.4rem!important}
#loginPage #divUsers .cardBox{margin:8px!important;background:none!important}
#loginPage #divUsers .cardFooter{background:none!important;padding:.4em 0 0!important}
#loginPage #divUsers .cardText{text-align:left!important;font-size:1.15rem;font-weight:600;color:${S.t}!important;padding:0!important}
#loginPage #divUsers .cardImageIcon{font-size:4.6rem!important;color:${papel?S.t:'#f4f4ee'}}
#loginPage #divUsers .card:hover .cardScalable,#loginPage #divUsers .card:focus .cardScalable{box-shadow:0 0 0 4px ${P}!important}
#loginPage .readOnlyContent{margin-top:1rem!important}
#loginPage .readOnlyContent .raised{display:inline-block;width:auto!important;margin:0 .6em .6em 0!important;padding:.75em 1.1em!important;background:${S.f}!important}
.layout-tv #loginPage::before{padding-top:15vh}
.layout-tv #loginPage{background-size:128px 128px,800px 800px,1920px 800px}
.layout-tv #loginPage>.padded-left{max-width:34rem}
.layout-mobile #loginPage{${dib?'padding-bottom:15.5rem!important;background-size:64px 64px,320px 320px,960px 400px;background-position:0 0,right -50px bottom -110px,center bottom -60px':''}}
.layout-mobile #loginPage::before{font-size:${e(3.5)};max-width:none;padding:70px 6% 0}
.layout-mobile #loginPage>.padded-left{max-width:none;margin:1.2rem 6% 0!important}

/* El reproductor: se navega la pelicula */
.videoOsdBottom{padding-top:120px!important;background:linear-gradient(rgba(4,5,9,0),rgba(4,5,9,.72) 45%,rgba(4,5,9,.94))!important;color:#f4f4ee!important}
.osdControls{padding:0 2.2%!important;max-width:none!important;width:auto!important}
.videoOsdBottom .osdTitle,.osdControls h3{color:#f4f4ee!important;font-weight:600;letter-spacing:-.04em;font-size:2.2em;margin:0 0 .3em}
.videoOsdBottom .material-icons,.videoOsdBottom .osdTimeText,.osdPositionText,.osdDurationText{color:#f4f4ee}
.osdPositionText,.osdDurationText{font-size:1.15em;font-weight:600}
.osdDurationText{margin-left:20px!important}
.osdHeader{background:linear-gradient(rgba(4,5,9,.85),rgba(4,5,9,0))!important;height:auto}
.osdHeader .MuiTypography-body1,.osdHeader .pageTitle{font-size:${e(1.9)}!important;font-weight:600!important;letter-spacing:-.045em;color:#f4f4ee!important;line-height:1.3!important;padding:.35em 0}
.osdHeader .MuiToolbar-root{min-height:72px}
.osdControls .mdl-slider-container:not(.osdVolumeSliderContainer){height:58px}
.osdControls .osdPositionSlider{height:58px!important;margin:0!important;top:0}
.osdControls .osdPositionSlider~.mdl-slider-background-flex-container{top:0!important;height:58px!important;overflow:visible}
.osdControls .osdPositionSlider~.mdl-slider-background-flex-container .mdl-slider-background-flex{top:0!important;height:58px!important;margin:0!important;border-radius:0!important;background:none!important;overflow:visible!important}
.osdControls .osdPositionSlider~.mdl-slider-background-flex-container .mdl-slider-background-flex-inner{height:58px!important;overflow:visible!important}
.osdControls .osdPositionSlider~.mdl-slider-background-flex-container{clip-path:inset(-80px -14px -10px 0)}
.osdControls .osdPositionSlider~.mdl-slider-background-flex-container .mdl-slider-background-upper{top:37px!important;height:2px!important;border-radius:0!important;background:rgba(244,244,238,.28)!important}
.osdControls .osdPositionSlider~.mdl-slider-background-flex-container .mdl-slider-background-lower{top:-10px!important;z-index:1;border-radius:0!important;overflow:visible!important;${surco(1)}}
.osdControls .osdPositionSlider~.mdl-slider-background-flex-container .mdl-slider-background-lower::after{${ola(1)}}
/* Lo que queda: puntos que empiezan donde acaba el agua */
.osdControls .osdPositionSlider~.mdl-slider-background-flex-container .mdl-slider-background-lower::before{content:"";position:absolute;left:100%;margin-left:6px;width:100vw;bottom:0;height:4px;background:repeating-linear-gradient(90deg,rgba(244,244,238,.75) 0 4px,transparent 4px 10px)}
.layout-tv .osdControls .osdPositionSlider~.mdl-slider-background-flex-container .mdl-slider-background-lower::before{bottom:4px}
.layout-tv .osdControls .osdPositionSlider~.mdl-slider-background-flex-container .mdl-slider-background-lower{top:-50px!important;${surco(2)}}
.layout-tv .osdControls .osdPositionSlider~.mdl-slider-background-flex-container .mdl-slider-background-lower::after{${ola(2)}}
.osdPositionSlider::-webkit-slider-thumb{-webkit-appearance:none;width:46px!important;height:42px!important;margin-top:-10px;border:0!important;box-shadow:none!important;transform:none!important;background:transparent!important}
.osdPositionSlider::-moz-range-thumb{width:46px!important;height:42px!important;border:0!important;transform:none!important;background:transparent!important}
.osdVolumeSlider::-webkit-slider-thumb{background:#ffd83d!important;border-radius:0!important;width:12px!important;height:20px!important}
.osdVolumeSlider::-moz-range-thumb{background:#ffd83d!important;border-radius:0!important;width:12px!important;height:20px!important}
.osdVolumeSliderContainer .mdl-slider-background-lower{background:repeating-linear-gradient(90deg,#f4f4ee 0,#f4f4ee 4px,transparent 4px,transparent 6px)!important}
.osdVolumeSliderContainer .mdl-slider-background-upper{background:none!important}
.osdVolumeSliderContainer .mdl-slider-background-flex{height:8px!important;margin-top:-4px!important;border-radius:0!important}
.osdVolumeSliderContainer .mdl-slider-background-flex-container{height:8px!important}
.osdControls .buttons{position:relative;min-height:84px;padding:0!important}
/* Los mandos van en el centro del hueco libre, nunca encima de los demas: hay peliculas con cinco botones mas */
.osdControls .buttons>div:first-child{display:flex;align-items:center;white-space:nowrap;margin:0 auto 0 0}
@media(min-width:1800px){.layout-desktop .osdControls .buttons>div:first-child{position:absolute;left:50%;top:50%;margin:0;-webkit-transform:translate(-50%,-50%);transform:translate(-50%,-50%)}}
@media(max-width:1279px){.layout-desktop .osdControls .buttons>div:first-child{order:-2;flex:0 0 100%;justify-content:center;margin:0 0 6px}}
@media(max-width:1499px){.layout-tv .osdControls .buttons>div:first-child{order:-2;flex:0 0 100%;justify-content:center;margin:0 0 6px}}
/* Los capitulos, postes que salen de la linea */
.osdControls .sliderMarkerContainer{top:26px;z-index:1}
.osdControls .sliderMarker{width:4px;height:8px;-webkit-transform:none;transform:none;margin-left:-2px}
.osdControls .sliderMarker.unwatched{background:rgba(244,244,238,.75)}.osdControls .sliderMarker.watched{background:${M[3]}}
.osdControls .buttons .osdTimeText{order:-1;margin:0 auto 0 0!important;font-size:1.05em}
.osdControls .buttons .paper-icon-button-light{margin:0 3px!important;border-radius:${r(1)}!important;border:1px solid transparent}
.osdControls .buttons .paper-icon-button-light:hover{background:rgba(244,244,238,.16)!important;color:#fff!important}
.osdControls .buttons>div:first-child .paper-icon-button-light{width:56px;height:56px;padding:0!important;border-color:rgba(244,244,238,.5);background:rgba(4,5,9,.5)}
.osdControls .buttons>div:first-child .btnPause{width:104px;height:72px;margin:0 10px!important;background:#ffd83d!important;border-color:#ffd83d}
.osdControls .buttons>div:first-child .btnPause .material-icons{color:#14120a!important;font-size:48px!important}
.osdControls .buttons>div:first-child .btnPause:hover{background:#fff!important}
.layout-tv .osdControls .buttons>div:first-child .paper-icon-button-light{width:80px;height:80px}
.layout-tv .osdControls .buttons>div:first-child .btnPause{width:148px;height:100px}
.layout-tv .osdControls .buttons{min-height:116px}
.layout-tv .videoOsdBottom .paper-icon-button-light:focus{background:#f4f4ee!important;box-shadow:0 0 0 5px #ffd83d!important}
.layout-tv .videoOsdBottom .paper-icon-button-light:focus .material-icons,.layout-tv .videoOsdBottom .paper-icon-button-light:focus{color:#14120a!important}
.layout-mobile .osdControls .buttons{padding-top:80px!important;min-height:0;justify-content:center}
.layout-mobile .osdControls .buttons>div:first-child{position:absolute;left:50%;top:38px;margin:0;-webkit-transform:translate(-50%,-50%);transform:translate(-50%,-50%)}
.layout-mobile .osdControls .buttons>div:first-child .paper-icon-button-light:not(.btnPause){width:52px;height:52px}
.nowPlayingBar{background:${S.c}!important;color:${S.t}!important;border-top:1px solid ${S.l}}
::selection{background:${P};color:${PT}}
`;
if(o.movimiento==='aparato'&&dib)['marq','espumaq','cascoq','surcoq'].forEach(k=>usadas.add(k));
const imagenes=`/* Los dibujos, una sola vez */\n:root{${[...usadas].map(k=>`--o-${k}:url(${a[k]})`).join(';\n')}}\n${o.movimiento==='aparato'&&dib?'@media (prefers-reduced-motion:reduce){*,::before,::after{-webkit-animation:none!important;animation:none!important;transition:none!important}:root{--o-mar:var(--o-marq);--o-espuma:var(--o-espumaq);--o-casco:var(--o-cascoq);--o-surco:var(--o-surcoq)}}\n':''}`;
return css.replace(/\n{2,}/g,'\n')+imagenes}
if(typeof module!=='undefined')module.exports={OPCIONES,piezas,tema,ponLetra:l=>LETRA=l};
