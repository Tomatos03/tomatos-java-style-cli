class A {
    List<CartDO> listCartItems(Long userId) {
        return cartMapper.selectList(
                Wrappers.<CartDO>lambdaQuery()
                        .eq(CartDO::getUserId, userId)
                        .orderByAsc(CartDO::getCreateTime)
        );
    }
}
