class A {
    public boolean isOverdue() {
        return UserCouponStatusEnum.AVAILABLE.equals(this.status)
                       && this.expireTime != null
                       && this.expireTime.isBefore(
                               LocalDateTime.now()
                       );
    }
}
