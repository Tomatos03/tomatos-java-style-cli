enum BizErrorCode {
    // 已废弃或很少使用
    USER_ID_IS_NULL(50011, "用户ID不能为空"),  // 拦截器保证非空，不再使用
    GOODS_INVENTORY_NOT_ENOUGH(50019, "SKU库存不足");
}
