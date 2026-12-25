package com.acme.billing;

import com.acme.billing.TaxCalculator;

public class UsTaxCalculator implements TaxCalculator {
    @Override
    public double computeTax(double subtotal) {
        return subtotal * 0.08;
    }

    public double totalWithTax(double subtotal) {
        return subtotal + computeTax(subtotal);
    }
}
