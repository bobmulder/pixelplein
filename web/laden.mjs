// Initializer voor trunk (data-initializer in index.html): trunk haalt de
// wasm op en meldt hier hoeveel bytes er binnen zijn. Het laadscherm zelf
// staat in index.html (window.pixelpleinLaden).
const scherm = () => window.pixelpleinLaden;

// De echte grootte van de wasm, uit de meta-tag die scripts/wasm-grootte.sh
// invult. Het totaal dat trunk meegeeft is de grootte van vóór wasm-opt.
const echteGrootte = () =>
  Number(document.querySelector('meta[name="pixelplein-wasm-bytes"]')?.content) || 0;

// Winit neemt de eventloop over met een exceptie; dat is geen fout.
const isControleflow = (reden) => /Using exceptions for control flow/.test(String(reden?.message || reden));

export default function laden() {
  const totaal = echteGrootte();
  let binnen = false;
  return {
    onStart: () => scherm()?.start(),
    onProgress: ({ current, total }) => {
      if (binnen) return;
      const eind = totaal || total;
      if (eind > 0 && current >= eind) {
        binnen = true;
        scherm()?.gedownload();
      } else {
        scherm()?.voortgang(current, totaal);
      }
    },
    onComplete: () => {},
    onSuccess: () => {},
    onFailure: (reden) => {
      if (!isControleflow(reden)) scherm()?.fout(reden);
    },
  };
}
