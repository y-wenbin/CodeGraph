package com.acme.billing;

public class UsTaxCalculatorTest {
    public void testTotalWithTax() {
        UsTaxCalculator calc = new UsTaxCalculator();
        double total = calc.totalWithTax(100.0);
        if (total <= 100.0) {
            throw new AssertionError("expected tax");
        }
    }
}
