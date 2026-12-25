export async function testExpressCheckoutE2e(page: any) {
  await page.getByTestId("pay-now-btn").click();
}
