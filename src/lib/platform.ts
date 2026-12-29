/** Which of the two front ends this is: the window (index.html) or the phone
 *  page (phone.html). The panels both use ask here for their few differences. */
const root = typeof document === "undefined" ? undefined : document.documentElement;
export const PHONE = root?.dataset.phone !== undefined;
