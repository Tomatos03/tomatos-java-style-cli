class A {
    Object f() {
        return specs.stream()
                    .collect(
                            Collectors.groupingBy(
                                    ProductSkuSpecDO::getSkuId,
                                    Collectors.mapping(
                                            ProductSkuSpecDO::getSpecValueId,
                                            Collectors.toList()
                                    )
                            )
                    );
    }
}
