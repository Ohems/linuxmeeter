/** The size of the page, for layouts CSS alone cannot make (phone page).
 *
 *  An iPhone opened from the home screen in landscape can report the upright
 *  height first and send no `resize` when that is corrected. So the height
 *  class comes from a media query, which is what the styles follow as well, and
 *  everything is read again shortly after each turn.
 */
/** Room for the routes, the scale and a theme's VU meter. The styles in
 *  PhoneStrip and phone.css use the same height. */
const TALL = "(min-height: 520px)";

class Viewport {
  width = $state(0);
  height = $state(0);
  tall = $state(false);

  constructor() {
    const query = window.matchMedia(TALL);
    const read = () => {
      this.width = document.documentElement.clientWidth;
      this.height = document.documentElement.clientHeight;
      this.tall = query.matches;
    };
    const settle = () => {
      read();
      for (const ms of [100, 400, 1000]) setTimeout(read, ms);
    };
    // `addListener`: iOS 12 has no `addEventListener` on media queries.
    query.addListener(read);
    for (const type of ["resize", "orientationchange", "pageshow"]) window.addEventListener(type, settle);
    settle();
  }
}

export const viewport = new Viewport();
