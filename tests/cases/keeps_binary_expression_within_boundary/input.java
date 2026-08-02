class A {
    boolean m(BigDecimal req) {
        return req.getAmount() != null && req.getAmount().compareTo(BigDecimal.ZERO) > 0;
    }
}
