class A {
    Map<Long, List<CartItem>> group(
            List<CartItem> items
    ) {
        Map<Long, List<CartItem>> grouped = items.stream()
                                                 .collect(
                                                         Collectors.groupingBy(
                                                                 item -> ObjectUtil.defaultIfNull(
                                                                         item.getShopId(),
                                                                         UNKNOWN_SHOP_ID
                                                                 ),
                                                                 LinkedHashMap::new,
                                                                 Collectors.toList()
                                                         )
                                                 );
        return grouped;
    }
}
