/** The admin password of the server under test; the CI sets the same one in the image. */
export const PASSWORD = process.env.STELLWERK_PASSWORD ?? "only-for-this-test";
