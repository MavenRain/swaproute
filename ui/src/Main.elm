module Main exposing (main)

import Api
import Browser
import Html exposing (Html, a, button, dd, div, dl, dt, form, h1, h2, header, input, label, li, nav, option, p, section, select, span, table, tbody, td, text, th, thead, tr, ul)
import Html.Attributes exposing (class, classList, disabled, placeholder, type_, value)
import Html.Events exposing (onClick, onInput, onSubmit)
import Json.Decode as D
import Ports
import Svg
import Svg.Attributes as SA
import Types
    exposing
        ( ApiError
        , CurveKind(..)
        , Hop
        , Page(..)
        , Pool
        , Quote
        , QuoteForm
        , QuoteStatus
        , RemoteData(..)
        , Route
        , RouteKind(..)
        , ServerMsg(..)
        , SplitLeg
        , SwapOutput
        , Token
        , apiErrorToString
        , emptyQuoteForm
        , pageLabel
        , statusClass
        , statusLabel
        )


liveBufferSize : Int
liveBufferSize =
    48


sparklineWidth : Float
sparklineWidth =
    480


sparklineHeight : Float
sparklineHeight =
    120


sparklinePadding : Float
sparklinePadding =
    8



-- MAIN ----------------------------------------------------------------------


main : Program D.Value Model Msg
main =
    Browser.element
        { init = init
        , update = update
        , subscriptions = subscriptions
        , view = view
        }


subscriptions : Model -> Sub Msg
subscriptions _ =
    Ports.wsMessage WsIncoming



-- MODEL ---------------------------------------------------------------------


type alias Flags =
    { apiBase : String
    }


type alias Model =
    { apiBase : String
    , page : Page
    , tokens : RemoteData (List Token)
    , pools : RemoteData (List Pool)
    , quoteForm : QuoteForm
    , quoteResult : RemoteData Quote
    , liveEnabled : Bool
    , liveFrames : List ( Int, Quote )
    , liveError : Maybe String
    }


flagsDecoder : D.Decoder Flags
flagsDecoder =
    D.map Flags (D.field "apiBase" D.string)


init : D.Value -> ( Model, Cmd Msg )
init raw =
    let
        apiBase =
            D.decodeValue flagsDecoder raw
                |> Result.map .apiBase
                |> Result.withDefault "http://127.0.0.1:3000"
    in
    ( { apiBase = apiBase
      , page = TokensPage
      , tokens = Loading
      , pools = NotAsked
      , quoteForm = emptyQuoteForm
      , quoteResult = NotAsked
      , liveEnabled = False
      , liveFrames = []
      , liveError = Nothing
      }
    , Api.fetchTokens apiBase TokensReceived
    )



-- UPDATE --------------------------------------------------------------------


type Msg
    = NavigateTo Page
    | TokensReceived (Result ApiError (List Token))
    | PoolsReceived (Result ApiError (List Pool))
    | QuoteFormChanged FormField String
    | QuoteSubmitted
    | QuoteReceived (Result ApiError Quote)
    | LiveToggled
    | WsIncoming D.Value


type FormField
    = TokenInField
    | TokenOutField
    | AmountInField
    | MaxHopsField


update : Msg -> Model -> ( Model, Cmd Msg )
update msg model =
    case msg of
        NavigateTo page ->
            navigateTo page model

        TokensReceived result ->
            ( { model | tokens = toRemoteData result }, Cmd.none )

        PoolsReceived result ->
            ( { model | pools = toRemoteData result }, Cmd.none )

        QuoteFormChanged field newValue ->
            ( { model | quoteForm = updateForm field newValue model.quoteForm }
            , Cmd.none
            )

        QuoteSubmitted ->
            ( { model | quoteResult = Loading }
            , Api.requestQuote model.apiBase model.quoteForm QuoteReceived
            )

        QuoteReceived result ->
            ( { model | quoteResult = toRemoteData result }, Cmd.none )

        LiveToggled ->
            toggleLive model

        WsIncoming value ->
            D.decodeValue Api.serverMsgDecoder value
                |> Result.map (handleServerMsg model)
                |> Result.withDefault ( model, Cmd.none )


toggleLive : Model -> ( Model, Cmd Msg )
toggleLive model =
    if model.liveEnabled then
        ( { model | liveEnabled = False }, Api.closeQuoteWs )

    else
        ( { model
            | liveEnabled = True
            , liveFrames = []
            , liveError = Nothing
          }
        , Api.openQuoteWs model.apiBase model.quoteForm
        )


handleServerMsg : Model -> ServerMsg -> ( Model, Cmd Msg )
handleServerMsg model msg =
    case msg of
        FrameMsg index quote ->
            ( { model
                | liveFrames =
                    List.take liveBufferSize
                        (( index, quote ) :: model.liveFrames)
                , liveError = Nothing
              }
            , Cmd.none
            )

        ErrorMsg message ->
            ( { model
                | liveError = Just message
                , liveEnabled = False
              }
            , Cmd.none
            )

        DoneMsg ->
            ( { model | liveEnabled = False }, Cmd.none )


toRemoteData : Result ApiError a -> RemoteData a
toRemoteData result =
    case result of
        Ok value ->
            Success value

        Err err ->
            Failure err


navigateTo : Page -> Model -> ( Model, Cmd Msg )
navigateTo page model =
    case page of
        TokensPage ->
            ( { model | page = page, tokens = loadingIfNotAsked model.tokens }
            , if isNotAsked model.tokens then
                Api.fetchTokens model.apiBase TokensReceived

              else
                Cmd.none
            )

        PoolsPage ->
            ( { model | page = page, pools = loadingIfNotAsked model.pools }
            , if isNotAsked model.pools then
                Api.fetchPools model.apiBase PoolsReceived

              else
                Cmd.none
            )

        QuotePage ->
            ( { model | page = page, tokens = loadingIfNotAsked model.tokens }
            , if isNotAsked model.tokens then
                Api.fetchTokens model.apiBase TokensReceived

              else
                Cmd.none
            )


isNotAsked : RemoteData a -> Bool
isNotAsked rd =
    case rd of
        NotAsked ->
            True

        _ ->
            False


loadingIfNotAsked : RemoteData a -> RemoteData a
loadingIfNotAsked rd =
    case rd of
        NotAsked ->
            Loading

        other ->
            other


updateForm : FormField -> String -> QuoteForm -> QuoteForm
updateForm field newValue form =
    case field of
        TokenInField ->
            { form | tokenIn = newValue }

        TokenOutField ->
            { form | tokenOut = newValue }

        AmountInField ->
            { form | amountIn = newValue }

        MaxHopsField ->
            { form | maxHops = newValue }



-- VIEW ----------------------------------------------------------------------


view : Model -> Html Msg
view model =
    div [ class "layout" ]
        [ viewHeader
        , viewNav model.page
        , viewPage model
        ]


viewHeader : Html Msg
viewHeader =
    header []
        [ h1 [] [ text "swaproute" ]
        , p [] [ text "DEX aggregator routing engine -- mock pool graph" ]
        ]


viewNav : Page -> Html Msg
viewNav active =
    nav []
        (List.map (navButton active) [ TokensPage, PoolsPage, QuotePage ])


navButton : Page -> Page -> Html Msg
navButton active page =
    button
        [ classList [ ( "active", active == page ) ]
        , onClick (NavigateTo page)
        ]
        [ text (pageLabel page) ]


viewPage : Model -> Html Msg
viewPage model =
    case model.page of
        TokensPage ->
            viewTokens model.tokens

        PoolsPage ->
            viewPools model.pools

        QuotePage ->
            viewQuotePage model


viewTokens : RemoteData (List Token) -> Html Msg
viewTokens rd =
    section [ class "panel" ]
        [ h2 [] [ text "Tokens" ]
        , viewRemoteData rd tokensTable
        ]


tokensTable : List Token -> Html Msg
tokensTable tokens =
    table []
        [ thead []
            [ tr []
                [ th [] [ text "Label" ]
                , th [] [ text "Address" ]
                ]
            ]
        , tbody [] (List.map tokenRow tokens)
        ]


tokenRow : Token -> Html Msg
tokenRow t =
    tr []
        [ td [ class "label" ] [ text t.label ]
        , td [ class "hex" ] [ text t.id ]
        ]


viewPools : RemoteData (List Pool) -> Html Msg
viewPools rd =
    section [ class "panel" ]
        [ h2 [] [ text "Pools" ]
        , viewRemoteData rd poolsTable
        ]


poolsTable : List Pool -> Html Msg
poolsTable pools =
    table []
        [ thead []
            [ tr []
                [ th [] [ text "ID" ]
                , th [] [ text "Curve" ]
                , th [] [ text "Token A" ]
                , th [] [ text "Reserve A" ]
                , th [] [ text "Token B" ]
                , th [] [ text "Reserve B" ]
                , th [] [ text "Fee (bps)" ]
                ]
            ]
        , tbody [] (List.map poolRow pools)
        ]


poolRow : Pool -> Html Msg
poolRow p =
    tr []
        [ td [] [ text (String.fromInt p.id) ]
        , td [] [ text (curveLabel p.curve) ]
        , td [ class "hex" ] [ text (shortHex p.tokenA) ]
        , td [] [ text p.reserveA ]
        , td [ class "hex" ] [ text (shortHex p.tokenB) ]
        , td [] [ text p.reserveB ]
        , td [] [ text (String.fromInt (curveFee p.curve)) ]
        ]


curveLabel : CurveKind -> String
curveLabel kind =
    case kind of
        ConstantProduct _ ->
            "cpmm"

        StableSwap _ ->
            "stable"


curveFee : CurveKind -> Int
curveFee kind =
    case kind of
        ConstantProduct { feeBps } ->
            feeBps

        StableSwap { feeBps } ->
            feeBps


shortHex : String -> String
shortHex hex =
    if String.length hex > 12 then
        String.left 6 hex ++ ".." ++ String.right 4 hex

    else
        hex


viewQuotePage : Model -> Html Msg
viewQuotePage model =
    div []
        [ viewQuoteForm model
        , viewQuoteResult model.quoteResult
        , viewLivePanel model
        ]


viewLivePanel : Model -> Html Msg
viewLivePanel model =
    section [ class "panel" ]
        [ h2 [] [ text "Live Quotes" ]
        , p []
            [ button
                [ classList
                    [ ( "primary", not model.liveEnabled )
                    , ( "active", model.liveEnabled )
                    ]
                , disabled (not (formValid model.quoteForm))
                , onClick LiveToggled
                ]
                [ text
                    (if model.liveEnabled then
                        "Stop Live"

                     else
                        "Start Live"
                    )
                ]
            ]
        , viewLiveError model.liveError
        , viewLiveFrames model.liveFrames
        ]


viewLiveError : Maybe String -> Html Msg
viewLiveError maybeErr =
    maybeErr
        |> Maybe.map (\m -> div [ class "error" ] [ text m ])
        |> Maybe.withDefault (text "")


viewLiveFrames : List ( Int, Quote ) -> Html Msg
viewLiveFrames frames =
    if List.isEmpty frames then
        p [ class "loading" ] [ text "no live frames yet" ]

    else
        div []
            [ viewSparkline frames
            , ul [ class "live-frames" ] (List.map liveFrameRow frames)
            ]


liveFrameRow : ( Int, Quote ) -> Html Msg
liveFrameRow ( index, q ) =
    li []
        [ span [ class "tick" ] [ text ("#" ++ String.fromInt index) ]
        , text " "
        , span [ class "hex" ] [ text (shortHex q.tokenIn) ]
        , text " -> "
        , span [ class "hex" ] [ text (shortHex q.tokenOut) ]
        , text " | out "
        , span [] [ text q.swap.amountOut ]
        , text " | impact "
        , span [] [ text (String.fromInt q.swap.priceImpactBps ++ " bps") ]
        , text " | "
        , span [ class (statusClass q.status) ] [ text (statusLabel q.status) ]
        ]


type alias SparkPoint =
    { index : Int
    , value : Float
    }


viewSparkline : List ( Int, Quote ) -> Html Msg
viewSparkline framesNewestFirst =
    let
        oldestFirst =
            List.reverse framesNewestFirst

        points =
            List.filterMap toSparkPoint oldestFirst
    in
    case points of
        [] ->
            text ""

        _ ->
            sparklineSvg points


toSparkPoint : ( Int, Quote ) -> Maybe SparkPoint
toSparkPoint ( index, q ) =
    String.toFloat q.swap.amountOut
        |> Maybe.map (\v -> { index = index, value = v })


sparklineSvg : List SparkPoint -> Html Msg
sparklineSvg points =
    let
        values =
            List.map .value points

        vMin =
            List.minimum values |> Maybe.withDefault 0

        vMax =
            List.maximum values |> Maybe.withDefault 1

        vSpan =
            if vMax - vMin < 1.0e-9 then
                1

            else
                vMax - vMin

        indices =
            List.map (\p -> toFloat p.index) points

        iMin =
            List.minimum indices |> Maybe.withDefault 0

        iMax =
            List.maximum indices |> Maybe.withDefault 1

        iSpan =
            if iMax - iMin < 1.0e-9 then
                1

            else
                iMax - iMin

        innerWidth =
            sparklineWidth - (2 * sparklinePadding)

        innerHeight =
            sparklineHeight - (2 * sparklinePadding)

        project p =
            let
                x =
                    sparklinePadding
                        + ((toFloat p.index - iMin) / iSpan)
                        * innerWidth

                y =
                    sparklinePadding
                        + innerHeight
                        - ((p.value - vMin) / vSpan)
                        * innerHeight
            in
            String.fromFloat x ++ "," ++ String.fromFloat y

        polyPoints =
            points
                |> List.map project
                |> String.join " "

        latest =
            List.head (List.reverse points)
    in
    div [ class "sparkline-wrap" ]
        [ Svg.svg
            [ SA.class "sparkline"
            , SA.viewBox
                ("0 0 "
                    ++ String.fromFloat sparklineWidth
                    ++ " "
                    ++ String.fromFloat sparklineHeight
                )
            , SA.preserveAspectRatio "none"
            ]
            [ Svg.rect
                [ SA.class "sparkline-bg"
                , SA.x "0"
                , SA.y "0"
                , SA.width (String.fromFloat sparklineWidth)
                , SA.height (String.fromFloat sparklineHeight)
                ]
                []
            , Svg.polyline
                [ SA.class "sparkline-line"
                , SA.fill "none"
                , SA.points polyPoints
                ]
                []
            ]
        , sparklineLegend vMin vMax latest
        ]


sparklineLegend : Float -> Float -> Maybe SparkPoint -> Html Msg
sparklineLegend vMin vMax latest =
    div [ class "sparkline-legend" ]
        [ span [ class "legend-label" ] [ text "min " ]
        , span [] [ text (formatFloat vMin) ]
        , span [ class "legend-sep" ] [ text " | max " ]
        , span [] [ text (formatFloat vMax) ]
        , span [ class "legend-sep" ] [ text " | last " ]
        , span []
            [ text
                (latest
                    |> Maybe.map (\p -> formatFloat p.value ++ " @#" ++ String.fromInt p.index)
                    |> Maybe.withDefault "-"
                )
            ]
        ]


formatFloat : Float -> String
formatFloat v =
    let
        rounded =
            toFloat (round v)
    in
    String.fromFloat rounded


viewQuoteForm : Model -> Html Msg
viewQuoteForm model =
    section [ class "panel" ]
        [ h2 [] [ text "Request a Quote" ]
        , form [ onSubmit QuoteSubmitted ]
            [ label []
                [ text "Token In"
                , tokenSelect model.tokens model.quoteForm.tokenIn TokenInField
                ]
            , label []
                [ text "Token Out"
                , tokenSelect model.tokens model.quoteForm.tokenOut TokenOutField
                ]
            , label []
                [ text "Amount In (raw)"
                , input
                    [ type_ "text"
                    , placeholder "1000000"
                    , value model.quoteForm.amountIn
                    , onInput (QuoteFormChanged AmountInField)
                    ]
                    []
                ]
            , label []
                [ text "Max Hops"
                , input
                    [ type_ "number"
                    , value model.quoteForm.maxHops
                    , onInput (QuoteFormChanged MaxHopsField)
                    ]
                    []
                ]
            , button
                [ type_ "submit"
                , class "primary"
                , disabled (not (formValid model.quoteForm))
                ]
                [ text "Find Route" ]
            ]
        ]


formValid : QuoteForm -> Bool
formValid f =
    not (String.isEmpty f.tokenIn)
        && not (String.isEmpty f.tokenOut)
        && f.tokenIn
        /= f.tokenOut
        && not (String.isEmpty f.amountIn)


tokenSelect : RemoteData (List Token) -> String -> FormField -> Html Msg
tokenSelect rd current field =
    case rd of
        Success tokens ->
            select [ onInput (QuoteFormChanged field) ]
                (option [ value "" ] [ text "-- select --" ]
                    :: List.map (tokenOption current) tokens
                )

        _ ->
            select [ disabled True ] [ option [] [ text "loading..." ] ]


tokenOption : String -> Token -> Html Msg
tokenOption current t =
    option
        [ value t.id
        , Html.Attributes.selected (t.id == current)
        ]
        [ text (t.label ++ " (" ++ shortHex t.id ++ ")") ]


viewQuoteResult : RemoteData Quote -> Html Msg
viewQuoteResult rd =
    case rd of
        NotAsked ->
            text ""

        Loading ->
            section [ class "panel" ]
                [ p [ class "loading" ] [ text "computing..." ] ]

        Failure err ->
            section [ class "panel" ]
                [ div [ class "error" ] [ text (apiErrorToString err) ] ]

        Success quote ->
            section [ class "panel result" ]
                [ h2 [] [ text "Quote" ]
                , quoteDetail quote
                ]


quoteDetail : Quote -> Html Msg
quoteDetail q =
    dl []
        [ dt [] [ text "Amount Out" ]
        , dd [] [ text q.swap.amountOut ]
        , dt [] [ text "Price Impact" ]
        , dd [] [ text (String.fromInt q.swap.priceImpactBps ++ " bps") ]
        , dt [] [ text "Gas Estimate" ]
        , dd [] [ text (String.fromInt q.gasEstimate) ]
        , dt [] [ text "Status" ]
        , dd [ class (statusClass q.status) ] [ text (statusLabel q.status) ]
        , dt [] [ text "Route" ]
        , dd [] [ routeView q.route ]
        ]


routeView : RouteKind -> Html Msg
routeView kind =
    case kind of
        SingleRoute route ->
            routeHopsView route

        SplitRoute legs ->
            div []
                (p [ class "split-tag" ]
                    [ text ("split across " ++ String.fromInt (List.length legs) ++ " paths") ]
                    :: List.map splitLegView legs
                )


splitLegView : SplitLeg -> Html Msg
splitLegView leg =
    div [ class "split-leg" ]
        [ p [ class "split-weight" ]
            [ text (formatWeight leg.weightBps) ]
        , routeHopsView leg.route
        ]


formatWeight : Int -> String
formatWeight bps =
    String.fromFloat (toFloat bps / 100) ++ "% (" ++ String.fromInt bps ++ " bps)"


routeHopsView : Route -> Html Msg
routeHopsView route =
    ul [ class "hops" ] (List.map hopView route.hops)


hopView : Hop -> Html Msg
hopView h =
    li []
        [ text
            ("pool #"
                ++ String.fromInt h.poolId
                ++ " -- "
                ++ shortHex h.tokenIn
                ++ " -> "
                ++ shortHex h.tokenOut
            )
        ]


viewRemoteData : RemoteData a -> (a -> Html Msg) -> Html Msg
viewRemoteData rd render =
    case rd of
        NotAsked ->
            p [ class "loading" ] [ text "idle" ]

        Loading ->
            p [ class "loading" ] [ text "loading..." ]

        Failure err ->
            div [ class "error" ] [ text (apiErrorToString err) ]

        Success value ->
            render value
