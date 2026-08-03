interface Mapper {
    int commitIfLockedByOrder(
            @Param(
                    "id"
            )
            Long id,
            @Param(
                    "userId"
            )
            Long userId,
            @Param(
                    "orderNo"
            )
            String orderNo
    );
}
