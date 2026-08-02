class A {
    void m(BigDecimal req) {
        AssertUtils.isTrue(
                req.getDiscountAmount() != null
                        && req.getDiscountAmount().compareTo(BigDecimal.ZERO) > 0
                        && req.getDiscountAmount().compareTo(threshold) < 0,
                BizErrorCode.COUPON_RULE_INVALID
        );
    }
}
