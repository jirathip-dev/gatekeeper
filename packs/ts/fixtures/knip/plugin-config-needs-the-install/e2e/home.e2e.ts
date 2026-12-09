import { expect, test } from "@playwright/test";
import { quadruple } from "../src/index";

test("quadruple", () => {
  expect(quadruple(1)).toBe(4);
});
